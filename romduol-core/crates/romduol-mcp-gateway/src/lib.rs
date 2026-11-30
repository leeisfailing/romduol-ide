//! MCP Gateway: manages Model Context Protocol servers
//!
//! Memory optimizations:
//! - Lazy connection: servers only connect when tools are requested
//! - Connection pooling: reuse connections instead of creating new ones
//! - Config stored once per server, not duplicated
//! - Proper async task management with JoinHandles
//! - Bounded tool caching to prevent unbounded memory growth

use rmcp::{
    service::RoleClient,
    transport::TokioChildProcess,
    ServiceExt,
};
use romduol_types::mcp::{MCPServerConfig, MCPStatus, TransportConfig};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tracing::{debug, info};

/// Handle to an MCP server connection
struct ServerHandle {
    status: MCPStatus,
    /// The RMCP peer client - wrapped in Option for lazy initialization
    client: Option<Arc<rmcp::Peer<RoleClient>>>,
    /// Server configuration (stored once, not cloned per request)
    config: Arc<MCPServerConfig>,
    /// Cached tools to avoid repeated round-trips
    /// Bounded to prevent unbounded memory growth
    tool_cache: Option<Vec<rmcp::model::Tool>>,
}

/// Configuration for gateway behavior
#[derive(Debug, Clone)]
pub struct GatewayConfig {
    /// Maximum number of tools to cache per server
    pub max_tools_per_server: usize,
    /// Maximum number of servers to keep connected simultaneously
    pub max_concurrent_connections: usize,
    /// Maximum number of servers to register (bounds registry growth)
    pub max_registered_servers: usize,
    /// Idle timeout before disconnecting unused servers (seconds)
    pub idle_timeout_secs: u64,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            max_tools_per_server: 100,
            max_concurrent_connections: 10,
            max_registered_servers: 50,
            idle_timeout_secs: 300, // 5 minutes
        }
    }
}

pub struct McpGateway {
    servers: RwLock<HashMap<String, ServerHandle>>,
    config: GatewayConfig,
    /// Track last access time for idle timeout
    access_times: Mutex<HashMap<String, std::time::Instant>>,
}

impl McpGateway {
    pub fn new() -> Self {
        Self::with_config(GatewayConfig::default())
    }

    pub fn with_config(config: GatewayConfig) -> Self {
        Self {
            servers: RwLock::new(HashMap::new()),
            config,
            access_times: Mutex::new(HashMap::new()),
        }
    }

    /// Register a server config without connecting (lazy connection)
    pub async fn register(&self, config: MCPServerConfig) -> anyhow::Result<()> {
        let mut servers = self.servers.write().await;

        // Check registered server limit
        if servers.len() >= self.config.max_registered_servers {
            // Find least recently used server to evict
            if let Some(lru_id) = self.find_lru_server(&servers).await {
                servers.remove(&lru_id);
            } else {
                return Err(anyhow::anyhow!(
                    "Maximum registered servers ({}) reached",
                    self.config.max_registered_servers
                ));
            }
        }

        // Check connection limit
        let connected_count = servers.values().filter(|h| h.status == MCPStatus::Connected).count();
        if connected_count >= self.config.max_concurrent_connections {
            // Find least recently used disconnected server to evict
            if let Some(lru_id) = self.find_lru_server(&servers).await {
                servers.remove(&lru_id);
            }
        }

        let server_name = config.name.clone();
        let handle = ServerHandle {
            status: MCPStatus::Disconnected,
            client: None,
            config: Arc::new(config),
            tool_cache: None,
        };

        servers.insert(server_name, handle);
        Ok(())
    }

    /// Connect to a server explicitly (eager connection)
    /// Returns error if server not registered or connection fails
    pub async fn connect(&self, config: MCPServerConfig) -> anyhow::Result<()> {
        let server_name = config.name.clone();

        // First register if not already registered
        {
            let mut servers = self.servers.write().await;
            if !servers.contains_key(&server_name) {
                // Check registered server limit
                if servers.len() >= self.config.max_registered_servers {
                    if let Some(lru_id) = self.find_lru_server(&servers).await {
                        servers.remove(&lru_id);
                    } else {
                        return Err(anyhow::anyhow!(
                            "Maximum registered servers ({}) reached",
                            self.config.max_registered_servers
                        ));
                    }
                }

                let handle = ServerHandle {
                    status: MCPStatus::Connecting,
                    client: None,
                    config: Arc::new(config),
                    tool_cache: None,
                };
                servers.insert(server_name.clone(), handle);
            }
        }

        // Now ensure connected (this will establish the connection)
        self.ensure_connected(&server_name).await?;
        Ok(())
    }

    /// Connect to a server (called lazily when tools are needed)
    async fn ensure_connected(&self, server_id: &str) -> anyhow::Result<Arc<rmcp::Peer<RoleClient>>> {
        // First check if already connected
        {
            let servers = self.servers.read().await;
            if let Some(handle) = servers.get(server_id) {
                if let Some(client) = &handle.client {
                    self.update_access_time(server_id).await;
                    return Ok(client.clone());
                }
            }
        }

        // Need to connect - get config and establish connection
        let config = {
            let servers = self.servers.read().await;
            servers.get(server_id)
                .map(|h| h.config.clone())
                .ok_or_else(|| anyhow::anyhow!("Server not found: {}", server_id))?
        };

        let client = self.establish_connection(config.as_ref()).await?;

        // Store client and update status
        {
            let mut servers = self.servers.write().await;
            if let Some(handle) = servers.get_mut(server_id) {
                handle.client = Some(client.clone());
                handle.status = MCPStatus::Connected;
            }
        }

        self.update_access_time(server_id).await;
        Ok(client)
    }

    /// Establish a connection to an MCP server
    async fn establish_connection(&self, config: &MCPServerConfig) -> anyhow::Result<Arc<rmcp::Peer<RoleClient>>> {
        match &config.transport {
            TransportConfig::Stdio { command, args, env } => {
                info!(command = ?command, "Connecting to MCP stdio server");
                let mut cmd = tokio::process::Command::new(command);
                cmd.args(args);
                if let Some(env_vars) = env {
                    cmd.envs(env_vars);
                }

                // Set up process isolation for sandboxing
                #[cfg(unix)]
                {
                    use std::os::unix::process::CommandExt;
                    // Create new process group for isolation
                    cmd.process_group(0);
                }

                let transport = TokioChildProcess::new(cmd)?;
                let service = ().serve(transport).await?;
                Ok(Arc::new(service.peer().clone()))
            }
            TransportConfig::SSE { url } => {
                info!(url = %url, "Connecting to MCP SSE server");
                // TODO: implement SSE transport
                Err(anyhow::anyhow!("SSE transport not yet implemented"))
            }
            TransportConfig::WebSocket { url } => {
                info!(url = %url, "Connecting to MCP WebSocket server");
                // TODO: implement WebSocket transport
                Err(anyhow::anyhow!("WebSocket transport not yet implemented"))
            }
        }
    }

    /// Get or fetch tools with caching
    pub async fn list_tools(&self, server_id: &str) -> anyhow::Result<Vec<rmcp::model::Tool>> {
        // Check cache first
        {
            let servers = self.servers.read().await;
            if let Some(handle) = servers.get(server_id) {
                if let Some(cached) = &handle.tool_cache {
                    self.update_access_time(server_id).await;
                    return Ok(cached.clone());
                }
            }
        }

        // Ensure connected and fetch tools
        let client = self.ensure_connected(server_id).await?;
        let tools = client.list_all_tools().await?;

        // Cache tools (bounded)
        {
            let mut servers = self.servers.write().await;
            if let Some(handle) = servers.get_mut(server_id) {
                if tools.len() <= self.config.max_tools_per_server {
                    handle.tool_cache = Some(tools.clone());
                } else {
                    // Truncate if too many tools
                    handle.tool_cache = Some(tools.into_iter().take(self.config.max_tools_per_server).collect());
                }
            }
        }

        self.update_access_time(server_id).await;
        Ok(tools)
    }

    /// Disconnect from a server and clean up resources
    pub async fn disconnect(&self, server_id: &str) {
        let mut servers = self.servers.write().await;
        if let Some(handle) = servers.get_mut(server_id) {
            // Drop client (closes connection)
            handle.client = None;
            // Clear tool cache
            handle.tool_cache = None;
            handle.status = MCPStatus::Disconnected;
        }
        // Remove from access times
        self.access_times.lock().await.remove(server_id);
    }

    /// Get server status
    pub async fn get_status(&self, server_id: &str) -> Option<MCPStatus> {
        let servers = self.servers.read().await;
        servers.get(server_id).map(|h| h.status.clone())
    }

    /// List all registered servers
    pub async fn list_servers(&self) -> Vec<(String, MCPStatus)> {
        let servers = self.servers.read().await;
        servers.iter()
            .map(|(k, v)| (k.clone(), v.status.clone()))
            .collect()
    }

    /// Clean up idle connections to free memory
    pub async fn cleanup_idle(&self) {
        let now = std::time::Instant::now();
        let mut to_disconnect = Vec::new();

        {
            let access_times = self.access_times.lock().await;
            for (server_id, last_access) in access_times.iter() {
                if now.duration_since(*last_access).as_secs() > self.config.idle_timeout_secs {
                    to_disconnect.push(server_id.clone());
                }
            }
        }

        for server_id in to_disconnect {
            debug!("Cleaning up idle server: {}", server_id);
            self.disconnect(&server_id).await;
        }
    }

    /// Get server config (without connecting)
    pub async fn get_config(&self, server_id: &str) -> Option<Arc<MCPServerConfig>> {
        let servers = self.servers.read().await;
        servers.get(server_id).map(|h| h.config.clone())
    }

    /// Update last access time for idle tracking
    async fn update_access_time(&self, server_id: &str) {
        self.access_times.lock().await.insert(server_id.to_string(), std::time::Instant::now());
    }

    /// Find least recently used server for eviction
    async fn find_lru_server(&self, servers: &HashMap<String, ServerHandle>) -> Option<String> {
        let access_times = self.access_times.lock().await;
        servers.iter()
            .filter(|(_, h)| h.status == MCPStatus::Disconnected)
            .min_by_key(|(id, _)| access_times.get(*id).copied().unwrap_or(std::time::Instant::now()))
            .map(|(id, _)| id.clone())
    }
}

// Implement Default for backwards compatibility
impl Default for McpGateway {
    fn default() -> Self {
        Self::new()
    }
}