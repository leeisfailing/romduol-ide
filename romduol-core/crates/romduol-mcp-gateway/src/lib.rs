//! MCP Gateway: manages Model Context Protocol servers

use rmcp::ServiceClient;
use romduol_types::mcp::{MCPServerConfig, MCPStatus, TransportConfig};
use std::collections::HashMap;
use tokio::sync::Mutex;
use tracing::{info, warn};

pub struct McpGateway {
    servers: Mutex<HashMap<String, ServerHandle>>,
}

struct ServerHandle {
    status: MCPStatus,
    client: Option<ServiceClient>,
    config: MCPServerConfig,
}

impl McpGateway {
    pub fn new() -> Self {
        Self {
            servers: Mutex::new(HashMap::new()),
        }
    }

    pub async fn connect(&self, config: MCPServerConfig) -> anyhow::Result<()> {
        let mut servers = self.servers.lock().await;

        match &config.transport {
            TransportConfig::Stdio { command, args, env } => {
                info!(command = ?command, "Connecting to MCP stdio server");
                // TODO: spawn process and establish stdio communication
            }
            TransportConfig::SSE { url } => {
                info!(url = %url, "Connecting to MCP SSE server");
            }
            TransportConfig::WebSocket { url } => {
                info!(url = %url, "Connecting to MCP WebSocket server");
            }
        }

        let handle = ServerHandle {
            status: MCPStatus::Connected,
            client: None,
            config,
        };

        servers.insert(String::new(), handle);
        Ok(())
    }

    pub async fn disconnect(&self, server_id: &str) {
        let mut servers = self.servers.lock().await;
        servers.remove(server_id);
    }
}