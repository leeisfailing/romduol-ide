//! Romduol IDE — Main Binary Entry Point
//!
//! This is the Rust sidecar process that communicates with the VS Code
//! workbench via JSON-RPC 2.0 over stdio.

use clap::{Parser, Subcommand};
use romduol_core::{open_database, AgentHost, LlmRouter, ToolExecutor, McpGateway, SkillParser};
use romduol_types::agent::{CreateSessionParams, SessionInfo, ProviderConfig};
use romduol_types::mcp::MCPServerConfig;
use romduol_types::skills::{SkillManifest, SkillEntrypoint, SkillCategory, SkillTrigger};
use romduol_types::store::ProviderRow;
use romduol_ipc::{IpcRunner, JsonRpcError, JsonRpcErrorCode, IpcHandler};
use romduol_store::Database;
use std::path::PathBuf;
use tracing::{info, warn, error, Level};
use uuid::Uuid;

#[derive(Parser)]
#[command(name = "romduol-sidecar")]
#[command(about = "Romduol IDE Rust Sidecar", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Database path (optional, defaults to config dir)
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// Log level
    #[arg(long, global = true, default_value = "info")]
    log_level: Level,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the IPC server (default mode for workbench integration)
    Serve,
    /// Initialize database and run migrations
    InitDb,
    /// List all sessions
    ListSessions,
    /// Create a new session
    NewSession {
        name: Option<String>,
        #[arg(long)]
        mode: Option<String>, // "IDE" | "Agent"
    },
    /// Test LLM provider
    TestProvider {
        provider: String,
        model: String,
        prompt: String,
    },
    /// Discover skills in a directory
    DiscoverSkills {
        path: PathBuf,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // Initialize tracing
    tracing_subscriber::fmt()
        .with_max_level(cli.log_level)
        .with_target(false)
        .init();

    info!("Romduol IDE sidecar starting...");

    match cli.command {
        Commands::Serve => {
            serve(cli.db).await?;
        }
        Commands::InitDb => {
            let db = open_database(cli.db).await?;
            info!("Database initialized successfully");
            db.pool().close().await;
        }
        Commands::ListSessions => {
            let db = open_database(cli.db).await?;
            list_sessions(&db).await?;
            db.pool().close().await;
        }
        Commands::NewSession { name, mode } => {
            let db = open_database(cli.db).await?;
            let session_id = create_session(&db, name, mode).await?;
            info!("Created session: {}", session_id);
            db.pool().close().await;
        }
        Commands::TestProvider { provider, model, prompt } => {
            test_provider(&provider, &model, &prompt).await?;
        }
        Commands::DiscoverSkills { path } => {
            discover_skills(&path).await?;
        }
    }

    Ok(())
}

async fn serve(db_path: Option<PathBuf>) -> anyhow::Result<()> {
    info!("Starting IPC server...");

    let db = open_database(db_path).await?;
    let mut host = AgentHost::new();
    let mut router = LlmRouter::new();
    let executor = ToolExecutor::new();
    let gateway = McpGateway::new();

    // Initialize services from database
    // Load and register LLM providers from database
    if let Ok(providers) = db.list_providers().await {
        for provider_row in providers {
            if provider_row.enabled {
                info!("Loading provider: {} ({})", provider_row.name, provider_row.id);
                let config = ProviderConfig {
                    id: provider_row.id.clone(),
                    name: provider_row.name,
                    api_key: provider_row.api_key_encrypted, // TODO: decrypt
                    base_url: provider_row.base_url,
                    extra: serde_json::from_value(provider_row.config_json).unwrap_or_default(),
                };

                // Try to create provider via factory
                if let Some(factory) = router.get_factory(&provider_row.id) {
                    match factory.create(config).await {
                        Ok(provider) => {
                            router.register_provider(provider);
                            info!("Registered provider: {}", provider_row.id);
                        }
                        Err(e) => {
                            warn!("Failed to create provider {}: {}", provider_row.id, e);
                        }
                    }
                } else {
                    warn!("No factory registered for provider type: {}", provider_row.id);
                }
            }
        }
    }

    // Run IPC handler
    let handler = IpcHandlerImpl {
        db,
        host,
        router,
        executor,
        gateway,
    };

    IpcRunner::new(handler).run().await?;

    Ok(())
}

async fn list_sessions(db: &Database) -> anyhow::Result<()> {
    let rows = db.list_sessions().await?;

    for row in rows {
        info!("{} | {} | {} | {} | {} | {}",
            row.id, row.name, row.mode, row.state, row.model_id, row.updated_at);
    }
    Ok(())
}

async fn create_session(
    db: &Database,
    name: Option<String>,
    mode: Option<String>,
) -> anyhow::Result<Uuid> {
    let name = name.unwrap_or_else(|| format!("New Session {}", Uuid::v7()));
    let mode = mode.unwrap_or_else(|| "IDE".to_string());

    // For CLI, use default provider/model (will be overridden by user config)
    let session = db.create_empty_session(&name, &mode, "anthropic", "claude-3-5-sonnet").await?;
    Ok(session.id)
}

async fn test_provider(_provider: &str, _model: &str, _prompt: &str) -> anyhow::Result<()> {
    // TODO: Implement provider testing
    info!("Provider test not yet implemented");
    Ok(())
}

async fn discover_skills(path: &std::path::Path) -> anyhow::Result<()> {
    let skills = SkillParser::discover(path)?;
    for skill in skills {
        info!("Found skill: {} - {}", skill.name, skill.description);
    }
    Ok(())
}

/// IPC handler implementing all sidecar methods
struct IpcHandlerImpl {
    db: Database,
    host: AgentHost,
    router: LlmRouter,
    executor: ToolExecutor,
    gateway: McpGateway,
}

#[async_trait::async_trait]
impl IpcHandler for IpcHandlerImpl {
    async fn handle_request(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, JsonRpcError> {
        match method {
            "session.create" => {
                let params: CreateSessionParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let id = self.host.create_session(params);
                Ok(serde_json::to_value(id).unwrap())
            }
            "session.list" => {
                let sessions = self.host.list_sessions();
                Ok(serde_json::to_value(sessions).unwrap())
            }
            "session.get" => {
                let id: Uuid = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                self.host.get_session(&id)
                    .map(|s| serde_json::to_value(s).unwrap())
                    .ok_or_else(|| JsonRpcError {
                        code: JsonRpcErrorCode::MethodNotFound as i32,
                        message: format!("Session {} not found", id),
                        data: None,
                    })
            }
            "message.send" => {
                // TODO: Implement message sending with LLM streaming
                Err(JsonRpcError {
                    code: JsonRpcErrorCode::MethodNotFound as i32,
                    message: "Not implemented".to_string(),
                    data: None,
                })
            }
            "tool.execute" => {
                // TODO: Implement tool execution
                Err(JsonRpcError {
                    code: JsonRpcErrorCode::MethodNotFound as i32,
                    message: "Not implemented".to_string(),
                    data: None,
                })
            }
            "mcp.connect" => {
                // TODO: Implement MCP connection
                Err(JsonRpcError {
                    code: JsonRpcErrorCode::MethodNotFound as i32,
                    message: "Not implemented".to_string(),
                    data: None,
                })
            }
            "skill.discover" => {
                let path: PathBuf = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let skills = SkillParser::discover(&path)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(skills).unwrap())
            }
            _ => Err(JsonRpcError {
                code: JsonRpcErrorCode::MethodNotFound as i32,
                message: format!("Method {} not found", method),
                data: None,
            }),
        }
    }

    async fn handle_notification(&self, method: &str, _params: &serde_json::Value) {
        match method {
            "session.heartbeat" => {
                // TODO: Update session last activity
            }
            "session.close" => {
                // TODO: Close session gracefully
            }
            _ => {
                warn!("Unknown notification: {}", method);
            }
        }
    }
}