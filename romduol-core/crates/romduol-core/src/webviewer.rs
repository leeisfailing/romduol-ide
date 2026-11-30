//! WebViewer Panel Service
//!
//! Provides an embedded webview panel for previewing running web development servers
//! (localhost:3000, 5173, 8080, etc.) within the IDE.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, info, warn};
use uuid::Uuid;

/// Configuration for the webviewer panel
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebViewerConfig {
    /// Default URL to load when no project is detected
    pub default_url: String,
    /// Whether to auto-reload when dev server restarts
    pub auto_reload: bool,
    /// Reload interval when waiting for server
    pub reload_interval: Duration,
    /// Maximum time to wait for dev server to start
    pub server_start_timeout: Duration,
    /// Whether to show developer tools by default
    pub show_dev_tools: bool,
    /// Custom headers to inject
    pub custom_headers: HashMap<String, String>,
    /// Allowed origins for CORS
    pub allowed_origins: Vec<String>,
}

impl Default for WebViewerConfig {
    fn default() -> Self {
        let mut custom_headers = HashMap::new();
        custom_headers.insert("X-Romduol-Preview".to_string(), "true".to_string());

        Self {
            default_url: "about:blank".to_string(),
            auto_reload: true,
            reload_interval: Duration::from_secs(2),
            server_start_timeout: Duration::from_secs(60),
            show_dev_tools: false,
            custom_headers,
            allowed_origins: vec!["http://localhost:*".to_string(), "http://127.0.0.1:*".to_string()],
        }
    }
}

/// State of the webviewer panel
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebViewerState {
    /// Panel is closed/hidden
    Closed,
    /// Panel is loading a URL
    Loading,
    /// Panel has loaded successfully
    Loaded,
    /// Panel encountered an error
    Error,
    /// Panel is waiting for dev server to start
    WaitingForServer,
}

/// WebViewer panel instance
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebViewerPanel {
    /// Unique panel ID
    pub id: String,
    /// Associated project ID (from web detector)
    pub project_id: Option<String>,
    /// Current URL being displayed
    pub url: String,
    /// Current state
    pub state: WebViewerState,
    /// Panel title
    pub title: String,
    /// Whether panel is visible
    pub visible: bool,
    /// Panel bounds (for persistence)
    pub bounds: Option<PanelBounds>,
    /// Creation timestamp
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// Last loaded timestamp
    pub last_loaded_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Error message if state is Error
    pub error_message: Option<String>,
}

/// Panel bounds for persistence
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Dev server process info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevServerProcess {
    /// Unique server ID
    pub id: String,
    /// Process ID
    pub pid: Option<u32>,
    /// Command used to start
    pub command: String,
    /// Working directory
    pub cwd: PathBuf,
    /// Port the server is running on
    pub port: u16,
    /// Process start time
    pub started_at: chrono::DateTime<chrono::Utc>,
    /// Process status
    pub status: DevServerStatus,
}

/// Dev server status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevServerStatus {
    Starting,
    Running,
    Stopped,
    Crashed,
    Unknown,
}

/// Events that can be sent to the webviewer
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebViewerEvent {
    /// Navigate to a URL
    Navigate { url: String },
    /// Reload current page
    Reload,
    /// Go back in history
    Back,
    /// Go forward in history
    Forward,
    /// Open developer tools
    OpenDevTools,
    /// Close developer tools
    CloseDevTools,
    /// Set zoom level
    SetZoom { level: f32 },
    /// Inject CSS
    InjectCss { css: String },
    /// Inject JavaScript
    InjectJs { js: String },
    /// Execute JavaScript and return result
    ExecuteJs { script: String, request_id: String },
    /// Resize panel
    Resize { width: u32, height: u32 },
    /// Toggle visibility
    ToggleVisibility,
    /// Close panel
    Close,
}

/// Events emitted by the webviewer
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebViewerNotification {
    /// Page started loading
    DidStartLoading { url: String },
    /// Page finished loading
    DidFinishLoad { url: String },
    /// Page failed to load
    DidFailLoad { url: String, error_code: i32, error_description: String },
    /// Page title changed
    DidChangeTitle { title: String },
    /// Dev server status changed
    DevServerStatusChanged { status: DevServerStatus, port: u16 },
    /// Console message from page
    ConsoleMessage { level: String, message: String, line: Option<u32> },
    /// JavaScript execution result
    JsResult { request_id: String, result: serde_json::Value },
    /// Panel closed
    Closed { panel_id: String },
}

/// WebViewer service for managing preview panels
pub struct WebViewerService {
    config: WebViewerConfig,
    panels: Arc<RwLock<HashMap<String, WebViewerPanel>>>,
    dev_servers: Arc<RwLock<HashMap<String, DevServerProcess>>>,
    event_tx: mpsc::UnboundedSender<(String, WebViewerEvent)>,
    notification_tx: mpsc::UnboundedSender<WebViewerNotification>,
}

impl WebViewerService {
    /// Create a new WebViewer service
    pub fn new(config: WebViewerConfig) -> (Self, mpsc::UnboundedReceiver<(String, WebViewerEvent)>, mpsc::UnboundedReceiver<WebViewerNotification>) {
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let (notification_tx, notification_rx) = mpsc::unbounded_channel();

        let service = Self {
            config,
            panels: Arc::new(RwLock::new(HashMap::new())),
            dev_servers: Arc::new(RwLock::new(HashMap::new())),
            event_tx,
            notification_tx,
        };

        (service, event_rx, notification_rx)
    }

    /// Create a new webview panel for a project
    pub async fn create_panel(&self, project_id: Option<String>, url: Option<String>) -> WebViewerPanel {
        let panel = WebViewerPanel {
            id: Uuid::v7().to_string(),
            project_id,
            url: url.unwrap_or_else(|| self.config.default_url.clone()),
            state: WebViewerState::Loading,
            title: "Preview".to_string(),
            visible: true,
            bounds: None,
            created_at: chrono::Utc::now(),
            last_loaded_at: None,
            error_message: None,
        };

        self.panels.write().await.insert(panel.id.clone(), panel.clone());

        info!("Created webview panel: {}", panel.id);
        panel
    }

    /// Get a panel by ID
    pub async fn get_panel(&self, panel_id: &str) -> Option<WebViewerPanel> {
        self.panels.read().await.get(panel_id).cloned()
    }

    /// List all panels
    pub async fn list_panels(&self) -> Vec<WebViewerPanel> {
        self.panels.read().await.values().cloned().collect()
    }

    /// Get panels for a specific project
    pub async fn get_panels_for_project(&self, project_id: &str) -> Vec<WebViewerPanel> {
        self.panels.read().await
            .values()
            .filter(|p| p.project_id.as_deref() == Some(project_id))
            .cloned()
            .collect()
    }

    /// Send an event to a panel
    pub async fn send_event(&self, panel_id: &str, event: WebViewerEvent) -> Result<(), String> {
        // Update local state first
        {
            let mut panels = self.panels.write().await;
            if let Some(panel) = panels.get_mut(panel_id) {
                match &event {
                    WebViewerEvent::Navigate { url } => {
                        panel.url = url.clone();
                        panel.state = WebViewerState::Loading;
                        panel.error_message = None;
                    }
                    WebViewerEvent::Reload => {
                        panel.state = WebViewerState::Loading;
                        panel.error_message = None;
                    }
                    WebViewerEvent::Close => {
                        panel.visible = false;
                        panel.state = WebViewerState::Closed;
                    }
                    WebViewerEvent::ToggleVisibility => {
                        panel.visible = !panel.visible;
                    }
                    WebViewerEvent::Resize { width, height } => {
                        panel.bounds = Some(PanelBounds {
                            x: panel.bounds.as_ref().map(|b| b.x).unwrap_or(0),
                            y: panel.bounds.as_ref().map(|b| b.y).unwrap_or(0),
                            width: *width,
                            height: *height,
                        });
                    }
                    _ => {}
                }
            } else {
                return Err(format!("Panel {} not found", panel_id));
            }
        }

        // Send to event channel for frontend
        self.event_tx.send((panel_id.to_string(), event))
            .map_err(|e| format!("Failed to send event: {}", e))?;

        Ok(())
    }

    /// Update panel state from frontend notification
    pub async fn handle_notification(&self, notification: WebViewerNotification) {
        match &notification {
            WebViewerNotification::DidStartLoading { url } => {
                if let Some(panel) = self.find_panel_by_url(url).await {
                    let mut panels = self.panels.write().await;
                    if let Some(p) = panels.get_mut(&panel.id) {
                        p.state = WebViewerState::Loading;
                        p.error_message = None;
                    }
                }
            }
            WebViewerNotification::DidFinishLoad { url } => {
                if let Some(panel) = self.find_panel_by_url(url).await {
                    let mut panels = self.panels.write().await;
                    if let Some(p) = panels.get_mut(&panel.id) {
                        p.state = WebViewerState::Loaded;
                        p.last_loaded_at = Some(chrono::Utc::now());
                        p.error_message = None;
                    }
                }
            }
            WebViewerNotification::DidFailLoad { url, error_code, error_description } => {
                if let Some(panel) = self.find_panel_by_url(url).await {
                    let mut panels = self.panels.write().await;
                    if let Some(p) = panels.get_mut(&panel.id) {
                        p.state = WebViewerState::Error;
                        p.error_message = Some(format!("Error {}: {}", error_code, error_description));
                    }
                }
            }
            WebViewerNotification::DidChangeTitle { title } => {
                // Try to find panel by title match or recent activity
                let mut panels = self.panels.write().await;
                for panel in panels.values_mut() {
                    if panel.visible && panel.state != WebViewerState::Closed {
                        panel.title = title.clone();
                        break;
                    }
                }
            }
            WebViewerNotification::DevServerStatusChanged { status, port } => {
                let mut dev_servers = self.dev_servers.write().await;
                for server in dev_servers.values_mut() {
                    if server.port == *port {
                        server.status = *status;
                    }
                }
            }
            WebViewerNotification::Closed { panel_id } => {
                let mut panels = self.panels.write().await;
                if let Some(panel) = panels.get_mut(panel_id) {
                    panel.state = WebViewerState::Closed;
                    panel.visible = false;
                }
            }
            _ => {}
        }

        // Forward to notification channel
        let _ = self.notification_tx.send(notification);
    }

    /// Find a panel by URL
    async fn find_panel_by_url(&self, url: &str) -> Option<WebViewerPanel> {
        self.panels.read().await
            .values()
            .find(|p| p.url == url)
            .cloned()
    }

    /// Register a dev server process (original signature)
    pub async fn register_dev_server(&self, project_id: &str, server: DevServerProcess) {
        let key = format!("{}:{}", project_id, server.port);
        self.dev_servers.write().await.insert(key, server);
    }

    /// Register a dev server process (IPC handler signature - creates DevServerProcess from params)
    pub async fn register_dev_server(
        &self,
        project_id: &str,
        workspace_path: &str,
        command: &str,
        port: u16,
    ) -> DevServerProcess {
        let server = DevServerProcess {
            id: Uuid::v7().to_string(),
            pid: None, // Will be filled in when process actually starts
            command: command.to_string(),
            cwd: PathBuf::from(workspace_path),
            port,
            started_at: chrono::Utc::now(),
            status: DevServerStatus::Starting,
        };

        let key = format!("{}:{}", project_id, port);
        self.dev_servers.write().await.insert(key, server.clone());

        info!("Registered dev server: {} for project {} on port {}", server.id, project_id, port);
        server
    }

    /// Get dev server for a project
    pub async fn get_dev_server(&self, project_id: &str, port: u16) -> Option<DevServerProcess> {
        let key = format!("{}:{}", project_id, port);
        self.dev_servers.read().await.get(&key).cloned()
    }

    /// List all dev servers for a project
    pub async fn list_dev_servers(&self, project_id: &str) -> Vec<DevServerProcess> {
        let prefix = format!("{}:", project_id);
        self.dev_servers.read().await
            .values()
            .filter(|s| s.cwd.to_string_lossy().contains(project_id))
            .cloned()
            .collect()
    }

    /// List all dev servers (IPC handler signature - no filter)
    pub async fn list_dev_servers(&self) -> Vec<DevServerProcess> {
        self.dev_servers.read().await.values().cloned().collect()
    }

    /// Stop a dev server
    pub async fn stop_dev_server(&self, server_id: &str) -> Result<(), String> {
        let mut dev_servers = self.dev_servers.write().await;
        if let Some(server) = dev_servers.get_mut(server_id) {
            server.status = DevServerStatus::Stopped;
            Ok(())
        } else {
            Err(format!("Dev server {} not found", server_id))
        }
    }

    /// Get dev server status for a project and port
    pub async fn get_dev_server_status(&self, project_id: &str, port: u16) -> Result<DevServerStatus, String> {
        let key = format!("{}:{}", project_id, port);
        self.dev_servers.read().await
            .get(&key)
            .map(|s| s.status)
            .ok_or_else(|| format!("Dev server not found for project {} on port {}", project_id, port))
    }

    /// Start monitoring a dev server URL (for panel-based monitoring)
    pub async fn monitor_dev_server(&self, panel_id: &str, url: String, timeout: Duration) {
        let panel_id = panel_id.to_string();
        let event_tx = self.event_tx.clone();
        let notification_tx = self.notification_tx.clone();
        let reload_interval = self.config.reload_interval;

        tokio::spawn(async move {
            let start = Instant::now();

            // Send initial waiting state
            let _ = event_tx.send((panel_id.clone(), WebViewerEvent::Navigate { url: "about:blank".to_string() }));

            while start.elapsed() < timeout {
                // Try to connect
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(2))
                    .build();

                if let Ok(client) = client {
                    if let Ok(response) = client.get(&url).send().await {
                        if response.status().is_success() {
                            // Server is ready, navigate to it
                            let _ = event_tx.send((panel_id.clone(), WebViewerEvent::Navigate { url }));
                            let _ = notification_tx.send(WebViewerNotification::DevServerStatusChanged {
                                status: DevServerStatus::Running,
                                port: url.parse::<u16>().unwrap_or(0),
                            });
                            return;
                        }
                    }
                }

                tokio::time::sleep(reload_interval).await;
            }

            // Timeout - show error
            let _ = notification_tx.send(WebViewerNotification::DidFailLoad {
                url,
                error_code: -1,
                error_description: "Dev server did not start within timeout".to_string(),
            });
        });
    }

    /// Start monitoring a dev server by process ID (IPC handler signature)
    pub async fn monitor_dev_server(&self, process_id: &str) {
        // Get the server info to construct the URL
        let server = {
            let dev_servers = self.dev_servers.read().await;
            dev_servers.values().find(|s| s.id == process_id).cloned()
        };

        if let Some(server) = server {
            let url = format!("http://localhost:{}", server.port);
            let panels = self.panels.read().await;
            // Find the panel associated with this project
            let panel = panels.values().find(|p| p.project_id.as_deref() == Some(&server.cwd.to_string_lossy().to_string()) ||
                p.project_id.as_deref().map(|pid| server.command.contains(pid)).unwrap_or(false));

            if let Some(panel) = panel {
                self.monitor_dev_server(&panel.id, url, self.config.server_start_timeout).await;
            }
        }
    }

    /// Auto-open webviewer for a detected web project (full WebProject)
    pub async fn auto_open_for_project(
        &self,
        project: &crate::web_detector::WebProject,
    ) -> Result<WebViewerPanel, String> {
        // Determine the best URL to open
        let url = if let Some(dev_url) = &project.dev_server_url {
            dev_url.clone()
        } else if let Some(port) = project.dev_server_port {
            format!("http://localhost:{}", port)
        } else if let Some(cmd) = self.get_dev_command(project) {
            // Server not running yet, we'll monitor it
            format!("http://localhost:{}", project.dev_server_port.unwrap_or(3000))
        } else {
            self.config.default_url.clone()
        };

        // Create panel
        let panel = self.create_panel(Some(project.id.clone()), Some(url.clone())).await;

        // If we have a dev command, try to start the server and monitor
        if let Some(dev_cmd) = self.get_dev_command(project) {
            // Notify that we're waiting for server
            let _ = self.send_event(&panel.id, WebViewerEvent::Navigate { url: "about:blank".to_string() }).await;

            // Start monitoring
            self.monitor_dev_server(&panel.id, url, self.config.server_start_timeout).await;
        } else {
            // Navigate directly
            let _ = self.send_event(&panel.id, WebViewerEvent::Navigate { url }).await;
        }

        Ok(panel)
    }

    /// Auto-open webviewer for a project by ID with workspace path and URL (IPC handler signature)
    pub async fn auto_open_for_project(
        &self,
        project_id: &str,
        workspace_path: &str,
        url: &str,
    ) -> Result<WebViewerPanel, String> {
        // Create panel with the given URL
        let panel = self.create_panel(Some(project_id.to_string()), Some(url.to_string())).await;

        // Navigate to the URL
        let _ = self.send_event(&panel.id, WebViewerEvent::Navigate { url: url.to_string() }).await;

        Ok(panel)
    }

    /// Get dev command for a project (delegates to detector)
    fn get_dev_command(&self, project: &crate::web_detector::WebProject) -> Option<String> {
        crate::web_detector::WebDetector::new().get_dev_command(project)
    }

    /// Close a panel
    pub async fn close_panel(&self, panel_id: &str) -> Result<(), String> {
        self.send_event(panel_id, WebViewerEvent::Close).await
    }

    /// Close all panels for a project
    pub async fn close_project_panels(&self, project_id: &str) {
        let panels = self.get_panels_for_project(project_id).await;
        for panel in panels {
            let _ = self.close_panel(&panel.id).await;
        }
    }

    /// Get notification receiver for frontend
    pub fn notification_receiver(&self) -> mpsc::UnboundedReceiver<WebViewerNotification> {
        // This would need a different approach - for now return empty
        // In practice, the service would be wrapped in an Arc and shared
        let (_, rx) = mpsc::unbounded_channel();
        rx
    }

    /// Update configuration
    pub fn update_config(&mut self, config: WebViewerConfig) {
        self.config = config;
    }
}

/// Builder for creating webviewer panels with common configurations
pub struct WebViewerPanelBuilder {
    service: Arc<WebViewerService>,
    project_id: Option<String>,
    url: Option<String>,
    title: Option<String>,
    bounds: Option<PanelBounds>,
    auto_monitor: bool,
}

impl WebViewerPanelBuilder {
    pub fn new(service: Arc<WebViewerService>) -> Self {
        Self {
            service,
            project_id: None,
            url: None,
            title: None,
            bounds: None,
            auto_monitor: true,
        }
    }

    pub fn project_id(mut self, project_id: String) -> Self {
        self.project_id = Some(project_id);
        self
    }

    pub fn url(mut self, url: String) -> Self {
        self.url = Some(url);
        self
    }

    pub fn title(mut self, title: String) -> Self {
        self.title = Some(title);
        self
    }

    pub fn bounds(mut self, bounds: PanelBounds) -> Self {
        self.bounds = Some(bounds);
        self
    }

    pub fn auto_monitor(mut self, auto_monitor: bool) -> Self {
        self.auto_monitor = auto_monitor;
        self
    }

    pub async fn build(self) -> Result<WebViewerPanel, String> {
        let panel = self.service.create_panel(self.project_id, self.url).await;

        if let Some(title) = self.title {
            let mut panels = self.service.panels.write().await;
            if let Some(p) = panels.get_mut(&panel.id) {
                p.title = title;
            }
        }

        if let Some(bounds) = self.bounds {
            let mut panels = self.service.panels.write().await;
            if let Some(p) = panels.get_mut(&panel.id) {
                p.bounds = Some(bounds);
            }
        }

        Ok(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web_detector::WebProject;
    use std::collections::HashMap;

    #[tokio::test]
    async fn test_create_panel() {
        let (service, _, _) = WebViewerService::new(WebViewerConfig::default());
        let panel = service.create_panel(None, Some("http://localhost:3000".to_string())).await;

        assert_eq!(panel.url, "http://localhost:3000");
        assert_eq!(panel.state, WebViewerState::Loading);
        assert!(panel.visible);
    }

    #[tokio::test]
    async fn test_send_event() {
        let (service, mut event_rx, _) = WebViewerService::new(WebViewerConfig::default());
        let panel = service.create_panel(None, None).await;

        service.send_event(&panel.id, WebViewerEvent::Navigate {
            url: "http://localhost:5173".to_string()
        }).await.unwrap();

        let (received_panel_id, event) = event_rx.recv().await.unwrap();
        assert_eq!(received_panel_id, panel.id);
        assert!(matches!(event, WebViewerEvent::Navigate { url } if url == "http://localhost:5173"));
    }

    #[tokio::test]
    async fn test_panel_visibility_toggle() {
        let (service, _, _) = WebViewerService::new(WebViewerConfig::default());
        let panel = service.create_panel(None, None).await;

        assert!(panel.visible);

        service.send_event(&panel.id, WebViewerEvent::ToggleVisibility).await.unwrap();

        let updated = service.get_panel(&panel.id).await.unwrap();
        assert!(!updated.visible);
    }

    #[tokio::test]
    async fn test_dev_server_registration() {
        let (service, _, _) = WebViewerService::new(WebViewerConfig::default());

        let server = DevServerProcess {
            id: "test-server-id".to_string(),
            pid: Some(12345),
            command: "npm run dev".to_string(),
            cwd: PathBuf::from("/test/project"),
            port: 3000,
            started_at: chrono::Utc::now(),
            status: DevServerStatus::Running,
        };

        service.register_dev_server("project-123", server.clone()).await;

        let retrieved = service.get_dev_server("project-123", 3000).await;
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().port, 3000);
    }
}