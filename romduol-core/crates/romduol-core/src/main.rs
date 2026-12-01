//! Romduol IDE — Main Binary Entry Point
//!
//! This is the Rust sidecar process that communicates with the VS Code
//! workbench via JSON-RPC 2.0 over stdio.

use clap::{Parser, Subcommand};
use romduol_agent_host::AgentHost;
use romduol_core::{open_database, Database, UpdateChecker, UpdateCheckerConfig, UpdateManager, UpdateConfig, UpdateChannel, UpdateService, UpdateServiceConfig, UpdateNotification, IPC_UPDATE_NOTIFICATION, WebDetector, WebDetectorConfig, WebViewerService, WebViewerConfig, WebProject, ProjectType};
use romduol_llm_router::LlmRouter;
use romduol_mcp_gateway::McpGateway;
use romduol_skills::{SkillExecutor, SkillParser};
use romduol_tool_executor::ToolExecutor;
use romduol_types::agent::{CreateSessionParams, SendMessageParams, ChatMessage, SessionMode};
use romduol_types::mcp::MCPServerConfig;
use romduol_types::skills::{SkillInvocationParams, SkillManifest};
use romduol_types::store::ProviderRow;
use romduol_ipc::{IpcRunner, JsonRpcError, JsonRpcErrorCode, IpcHandler, method};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, warn, error, Level};
use uuid::Uuid;

#[derive(Parser)]
#[command(name = "cam")]
#[command(about = "Cam IDE Rust Sidecar", long_about = None)]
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
    /// Check for updates
    CheckUpdate {
        /// Update channel to check
        #[arg(long, default_value = "stable")]
        channel: String,
    },
    /// Apply pending update
    ApplyUpdate {
        /// Version to apply (optional, uses latest prepared)
        #[arg(long)]
        version: Option<String>,
    },
    /// Rollback to previous version
    Rollback,
    /// Show update status
    UpdateStatus,
    /// Open a directory in the default editor
    Open {
        /// Directory path to open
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
        Commands::CheckUpdate { channel } => {
            let update_channel = match channel.as_str() {
                "stable" => UpdateChannel::Stable,
                "beta" => UpdateChannel::Beta,
                "nightly" => UpdateChannel::Nightly,
                _ => {
                    error!("Invalid channel: {}. Use stable, beta, or nightly", channel);
                    std::process::exit(1);
                }
            };

            let checker_config = UpdateCheckerConfig {
                channel: update_channel,
                ..Default::default()
            };

            let checker = UpdateChecker::new(checker_config)?;
            match checker.check_for_updates().await? {
                Some(release) => {
                    info!("Update available: {} -> {}", env!("CARGO_PKG_VERSION"), release.version);
                    info!("Channel: {:?}", release.channel);
                    info!("Release notes: {}", release.body);
                    info!("Download URL: {}", release.html_url);
                    for asset in &release.assets {
                        info!("  Asset: {} ({} bytes)", asset.name, asset.size);
                    }
                }
                None => {
                    info!("Already on latest version: {}", env!("CARGO_PKG_VERSION"));
                }
            }
        }
        Commands::ApplyUpdate { version } => {
            let updater_config = UpdateConfig::default();
            let checker_config = UpdateCheckerConfig::default();

            let manager = UpdateManager::new(checker_config, updater_config)?;

            if let Some(version) = version {
                info!("Applying update to version: {}", version);
                // TODO: Implement specific version application
            } else {
                info!("Checking for pending update...");
                if let Some(release) = checker.check_for_updates().await? {
                    let update_path = manager.updater.prepare_update(&release).await?;
                    manager.updater.apply_update(&update_path, &release).await?;
                    info!("Update applied successfully. Please restart the application.");
                } else {
                    info!("No update available to apply");
                }
            }
        }
        Commands::Rollback => {
            let updater_config = UpdateConfig::default();
            let checker_config = UpdateCheckerConfig::default();

            let manager = UpdateManager::new(checker_config, updater_config)?;
            manager.rollback().await?;
            info!("Rollback completed. Please restart the application.");
        }
        Commands::UpdateStatus => {
            let updater_config = UpdateConfig::default();
            let checker_config = UpdateCheckerConfig::default();

            let manager = UpdateManager::new(checker_config, updater_config)?;
            let progress = manager.progress().await;

            info!("Update Status:");
            info!("  Current Version: {}", progress.current_version);
            info!("  Target Version: {:?}", progress.target_version);
            info!("  Channel: {:?}", progress.channel);
            info!("  Status: {:?}", progress.status);
            info!("  Progress: {} / {} bytes", progress.bytes_downloaded, progress.total_bytes);
            if let Some(error) = progress.error {
                info!("  Error: {}", error);
            }
            if let Some(started) = progress.started_at {
                info!("  Started: {}", started);
            }
            if let Some(completed) = progress.completed_at {
                info!("  Completed: {}", completed);
            }
        }
        Commands::Open { path } => {
            open_editor(&path)?;
        }
    }

    Ok(())
}

fn open_editor(path: &Path) -> anyhow::Result<()> {
    info!("Opening editor for path: {:?}", path);

    // Try different ways to open the editor
    let path_str = path.to_string_lossy();

    // On Windows, try 'code' (VS Code) and 'cam' (this binary)
    #[cfg(windows)]
    {
        // First try 'code' command (VS Code CLI)
        let result = std::process::Command::new("code")
            .arg(path_str)
            .spawn();

        match result {
            Ok(_) => {
                info!("Opened with VS Code CLI");
                return Ok(());
            }
            Err(e) => {
                warn!("Failed to open with 'code': {}", e);
            }
        }
    }

    // Try 'cam' command to open the directory
    let result = std::process::Command::new("cam")
        .arg(path_str)
        .spawn();

    match result {
        Ok(_) => {
            info!("Opened with cam");
            Ok(())
        }
        Err(e) => {
            Err(anyhow::anyhow!("Failed to open editor for {}: {}", path_str, e))
        }
    }

    Ok(())
}

async fn serve(db_path: Option<PathBuf>) -> anyhow::Result<()> {
    info!("Starting IPC server...");

    let db = Arc::new(open_database(db_path).await?);
    let router = Arc::new(LlmRouter::new());
    let tool_executor = Arc::new(ToolExecutor::new());
    let mcp_gateway = Arc::new(McpGateway::new());
    let skill_executor = Arc::new(SkillExecutor::new());

    // Initialize services from database
    // Load and register LLM providers from database
    if let Ok(providers) = db.list_providers().await {
        for provider_row in providers {
            if provider_row.enabled {
                info!("Loading provider: {} ({})", provider_row.name, provider_row.id);
                let config = romduol_types::agent::ProviderConfig {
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

    // Create AgentHost with all services
    let host = Arc::new(RwLock::new(AgentHost::new(
        db.clone(),
        router.clone(),
        tool_executor.clone(),
        mcp_gateway.clone(),
        skill_executor.clone(),
    )));

    // Load persisted sessions on startup
    if let Ok(sessions) = db.list_sessions().await {
        for session_row in sessions {
            if session_row.deleted_at.is_none() {
                info!("Restoring session: {} ({})", session_row.id, session_row.name);
                // Session will be loaded lazily on first access
            }
        }
    }

    // Initialize web detector and viewer services
    let web_detector = Arc::new(WebDetector::new(WebDetectorConfig::default()));
    let web_viewer = Arc::new(WebViewerService::new(WebViewerConfig::default()));

    // Initialize update service
    let checker_config = UpdateCheckerConfig::default();
    let updater_config = UpdateConfig::default();
    let service_config = UpdateServiceConfig::default();

    let (update_service, mut notification_receiver) = UpdateService::new(
        checker_config,
        updater_config,
        service_config,
    ).expect("Failed to create update service");

    let update_service = Arc::new(tokio::sync::RwLock::new(Some(update_service)));

    // Start the update service
    {
        let svc = update_service.read().await;
        if let Some(s) = svc.as_ref() {
            s.start().await;
        }
    }

    // Spawn notification forwarding task
    let update_service_for_notifications = update_service.clone();
    tokio::spawn(async move {
        while let Some(notification) = notification_receiver.recv().await {
            // In a real implementation, this would send via IPC to the VS Code frontend
            // For now, we log it and store it in the service for polling
            info!("Update notification: {:?}", notification);
            // The notification can be retrieved via update/status or update/check
        }
    });

    // Run IPC handler
    let handler = IpcHandlerImpl {
        db: db.clone(),
        host: host.clone(),
        router: router.clone(),
        executor: tool_executor.clone(),
        gateway: mcp_gateway.clone(),
        skill_executor: skill_executor.clone(),
        web_detector: web_detector.clone(),
        web_viewer: web_viewer.clone(),
        update_service: update_service.clone(),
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
    db: Arc<Database>,
    host: Arc<RwLock<AgentHost>>,
    router: Arc<LlmRouter>,
    executor: Arc<ToolExecutor>,
    gateway: Arc<McpGateway>,
    skill_executor: Arc<SkillExecutor>,
    web_detector: Arc<WebDetector>,
    web_viewer: Arc<WebViewerService>,
    update_service: Arc<tokio::sync::RwLock<Option<UpdateService>>>,
}

#[async_trait::async_trait]
impl IpcHandler for IpcHandlerImpl {
    async fn handle_request(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, JsonRpcError> {
        match method {
            "session.create" => {
                let params: CreateSessionParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let id = host.create_session(params).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(id).unwrap())
            }
            "session.list" => {
                let host = self.host.read().await;
                let sessions = host.list_sessions().await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(sessions).unwrap())
            }
            "session.get" => {
                let id: Uuid = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let session = host.get_session(&id).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                session
                    .map(|s| serde_json::to_value(s).unwrap())
                    .ok_or_else(|| JsonRpcError {
                        code: JsonRpcErrorCode::MethodNotFound as i32,
                        message: format!("Session {} not found", id),
                        data: None,
                    })
            }
            "session.delete" => {
                let id: Uuid = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                host.delete_session(id).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            "session.fork" => {
                #[derive(serde::Deserialize)]
                struct ForkParams {
                    session_id: Uuid,
                    branch_name: String,
                }
                let params: ForkParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let branch_id = host.fork_session(params.session_id, params.branch_name).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(branch_id).unwrap())
            }
            "session.switch_branch" => {
                #[derive(serde::Deserialize)]
                struct SwitchParams {
                    session_id: Uuid,
                    branch_id: Uuid,
                }
                let params: SwitchParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                host.switch_branch(params.session_id, params.branch_id).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            "message.send" => {
                let params: SendMessageParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let result = host.send_message(params).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(result).unwrap())
            }
            "tool.execute" => {
                #[derive(serde::Deserialize)]
                struct ToolExecParams {
                    session_id: Uuid,
                    call: romduol_types::agent::ToolCall,
                }
                let params: ToolExecParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let result = self.executor.execute_call(&params.call).await;
                Ok(serde_json::to_value(result).unwrap())
            }
            "mcp.connect" => {
                let config: MCPServerConfig = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                self.gateway.connect(config).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            "mcp.disconnect" => {
                let server_id: String = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                self.gateway.disconnect(&server_id).await;
                Ok(serde_json::json!({ "success": true }))
            }
            "mcp.list_tools" => {
                let server_id: String = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let tools = host.list_mcp_tools(&server_id).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(tools).unwrap())
            }
            "skill.discover" => {
                let path: PathBuf = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let skills = host.discover_skills(&path).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(skills).unwrap())
            }
            "skill.invoke" => {
                let params: SkillInvocationParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let results = host.invoke_skill(params.session_id, params).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(results).unwrap())
            }
            "provider.list" => {
                let providers = self.router.list_providers().await;
                Ok(serde_json::to_value(providers).unwrap())
            }
            "model.list" => {
                let provider_id: Option<String> = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                // TODO: Implement model listing from router
                Ok(serde_json::json!([]))
            }
            "session.attach_file" => {
                #[derive(serde::Deserialize)]
                struct AttachFileParams {
                    session_id: Uuid,
                    path: String,
                    content_hash: Option<String>,
                    language_id: Option<String>,
                }
                let params: AttachFileParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let file_id = host.attach_file(params.session_id, params.path, params.content_hash, params.language_id).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(file_id).unwrap())
            }
            "session.add_memory" => {
                #[derive(serde::Deserialize)]
                struct AddMemoryParams {
                    session_id: Uuid,
                    category: String,
                    title: String,
                    content: String,
                    relevance_score: f32,
                }
                let params: AddMemoryParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let host = self.host.read().await;
                let memory_id = host.add_memory(params.session_id, params.category, params.title, params.content, params.relevance_score).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(memory_id).unwrap())
            }
            "system.health" => {
                Ok(serde_json::json!({
                    "status": "healthy",
                    "uptime_ms": 0, // TODO: track uptime
                    "version": env!("CARGO_PKG_VERSION"),
                    "pid": std::process::id()
                }))
            }
            // Web Project Detection
            method::WEB_PROJECT_DETECT => {
                let params: romduol_ipc::WebDetectParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let result = self.web_detector.detect(&params.workspace_path).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(result).unwrap())
            }
            method::WEB_PROJECT_LIST => {
                let _params: romduol_ipc::WebListProjectsParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let projects = self.web_detector.list_projects().await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "projects": projects }))
            }
            method::WEB_PROJECT_OPEN_PREVIEW => {
                let params: romduol_ipc::WebOpenPreviewParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let project = self.web_detector.get_project(&params.project_id).await
                    .ok_or_else(|| JsonRpcError { code: JsonRpcErrorCode::MethodNotFound as i32, message: format!("Project {} not found", params.project_id), data: None })?;

                let url = params.url.unwrap_or_else(|| project.dev_server_url.clone().unwrap_or_else(|| format!("http://localhost:{}", project.dev_server_port.unwrap_or(3000))));
                let panel = self.web_viewer.auto_open_for_project(&project.id, &params.workspace_path, &url).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(romduol_ipc::WebOpenPreviewResult {
                    panel_id: panel.id,
                    url: panel.url,
                }).unwrap())
            }
            method::WEB_PROJECT_CLOSE_PREVIEW => {
                let params: romduol_ipc::WebClosePreviewParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                self.web_viewer.close_panel(&params.panel_id).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            // WebViewer events
            method::WEB_VIEWER_NAVIGATE => {
                let params: romduol_ipc::WebViewerNavigateParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                self.web_viewer.send_event(&params.panel_id, romduol_core::webviewer::WebViewerEvent::Navigate(params.url)).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            method::WEB_VIEWER_RELOAD => {
                let panel_id: String = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                self.web_viewer.send_event(&panel_id, romduol_core::webviewer::WebViewerEvent::Reload).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            method::WEB_VIEWER_EVENT => {
                let params: romduol_ipc::WebViewerEventParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                self.web_viewer.send_event(&params.panel_id, params.event).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            // Dev Server
            method::WEB_DEV_SERVER_START => {
                let params: romduol_ipc::WebDevServerStartParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let process = self.web_viewer.register_dev_server(
                    &params.project_id,
                    &params.workspace_path,
                    &params.command,
                    params.port,
                ).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                // Start monitoring
                self.web_viewer.monitor_dev_server(process.id).await;
                Ok(serde_json::to_value(process).unwrap())
            }
            method::WEB_DEV_SERVER_STOP => {
                let project_id: String = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                // Find and stop the dev server for this project
                let servers = self.web_viewer.list_dev_servers().await;
                for server in servers {
                    if server.cwd == project_id || server.command.contains(&project_id) {
                        self.web_viewer.stop_dev_server(&server.id).await
                            .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                        break;
                    }
                }
                Ok(serde_json::json!({ "success": true }))
            }
            method::WEB_DEV_SERVER_STATUS => {
                let params: romduol_ipc::WebDevServerStatusParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let status = self.web_viewer.get_dev_server_status(&params.project_id, params.port).await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::to_value(status).unwrap())
            }
            // Update management - Check for updates
            method::UPDATE_CHECK => {
                let _params: romduol_ipc::UpdateCheckParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let service = self.update_service.read().await;
                let service = service.as_ref()
                    .ok_or_else(|| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: "Update service not initialized".to_string(), data: None })?;
                service.trigger_check().await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            // Update management - Get update status
            method::UPDATE_STATUS => {
                let service = self.update_service.read().await;
                let service = service.as_ref()
                    .ok_or_else(|| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: "Update service not initialized".to_string(), data: None })?;
                let progress = service.progress().await;
                Ok(serde_json::to_value(progress).unwrap())
            }
            // Update management - Apply update
            method::UPDATE_APPLY => {
                let service = self.update_service.read().await;
                let service = service.as_ref()
                    .ok_or_else(|| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: "Update service not initialized".to_string(), data: None })?;
                service.apply_update().await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            // Update management - Rollback update
            method::UPDATE_ROLLBACK => {
                let service = self.update_service.read().await;
                let service = service.as_ref()
                    .ok_or_else(|| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: "Update service not initialized".to_string(), data: None })?;
                service.rollback().await
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: e.to_string(), data: None })?;
                Ok(serde_json::json!({ "success": true }))
            }
            // Update management - Get config
            method::UPDATE_CONFIG_GET => {
                let service = self.update_service.read().await;
                let service = service.as_ref()
                    .ok_or_else(|| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: "Update service not initialized".to_string(), data: None })?;
                let config = service.config();
                Ok(serde_json::json!({
                    "check_interval_hours": config.check_interval_hours,
                    "check_on_startup": config.check_on_startup,
                    "notify_only_on_new": config.notify_only_on_new,
                    "auto_download": config.auto_download,
                    "auto_apply": config.auto_apply,
                    "channel": match config.channel {
                        UpdateChannel::Stable => "stable",
                        UpdateChannel::Beta => "beta",
                        UpdateChannel::Nightly => "nightly",
                    }
                }))
            }
            // Update management - Set config
            method::UPDATE_CONFIG_SET => {
                let params: romduol_ipc::UpdateConfigParams = serde_json::from_value(params)
                    .map_err(|e| JsonRpcError { code: JsonRpcErrorCode::InvalidParams as i32, message: e.to_string(), data: None })?;
                let service = self.update_service.read().await;
                let service = service.as_ref()
                    .ok_or_else(|| JsonRpcError { code: JsonRpcErrorCode::InternalError as i32, message: "Update service not initialized".to_string(), data: None })?;

                let mut current_config = service.config().clone();

                if let Some(v) = params.check_interval_hours {
                    current_config.check_interval_hours = v;
                }
                if let Some(v) = params.check_on_startup {
                    current_config.check_on_startup = v;
                }
                if let Some(v) = params.notify_only_on_new {
                    current_config.notify_only_on_new = v;
                }
                if let Some(v) = params.auto_download {
                    current_config.auto_download = v;
                }
                if let Some(v) = params.auto_apply {
                    current_config.auto_apply = v;
                }
                if let Some(v) = params.channel {
                    current_config.channel = match v.as_str() {
                        "stable" => UpdateChannel::Stable,
                        "beta" => UpdateChannel::Beta,
                        "nightly" => UpdateChannel::Nightly,
                        _ => current_config.channel,
                    };
                }

                drop(service); // Release lock before mutating
                let mut service = self.update_service.write().await;
                if let Some(svc) = service.as_mut() {
                    svc.set_config(current_config);
                }

                Ok(serde_json::json!({ "success": true }))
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