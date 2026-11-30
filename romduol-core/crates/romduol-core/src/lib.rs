//! Romduol IDE Core Library
//!
//! Re-exports public API for the Romduol sidecar.

pub use romduol_store::Database;

pub mod updater;
pub mod update_checker;
pub mod update_service;
pub mod web_detector;
pub mod webviewer;

use romduol_store::Database as StoreDatabase;
use romduol_types::RomduolError;
use std::path::PathBuf;

// Re-export web detector and viewer types
pub use web_detector::{
    WebDetector, WebDetectorConfig, WebProject, ProjectType, DetectionResult,
};
pub use webviewer::{
    WebViewerService, WebViewerConfig, WebViewerPanel, WebViewerState,
    WebViewerEvent, WebViewerNotification, DevServerProcess, DevServerStatus,
    PanelBounds, WebViewerPanelBuilder,
};

// Re-export update types
pub use updater::{UpdateConfig, UpdateManager, UpdateProgress, UpdateStatus, ReleaseInfo, ReleaseAsset, UpdateChannel};
pub use update_checker::{UpdateChecker, UpdateCheckerConfig};
pub use update_service::{UpdateService, UpdateServiceConfig, UpdateNotification, IPC_UPDATE_NOTIFICATION, ipc_methods};

/// Open (or create) the SQLite database at *path* and run migrations.
/// If path is None, uses the default config directory.
pub async fn open_database(path: Option<PathBuf>) -> Result<Database, RomduolError> {
    let db_path = if let Some(p) = path {
        p.to_string_lossy().to_string()
    } else {
        let config_dir = dirs::config_dir()
            .ok_or_else(|| RomduolError::Config("Could not find config directory".into()))?
            .join("Romduol");
        std::fs::create_dir_all(&config_dir).map_err(|e| RomduolError::Config(Box::new(e)))?;
        config_dir.join("romduol.db").to_string_lossy().to_string()
    };

    StoreDatabase::new(&db_path).await.map(Database)
}

/// Wrapper around the store Database for the core crate
#[derive(Clone)]
pub struct Database {
    inner: StoreDatabase,
}

impl Database {
    pub fn pool(&self) -> &sqlx::SqlitePool {
        self.inner.pool()
    }

    pub async fn list_sessions(&self) -> Result<Vec<romduol_types::store::SessionRow>, RomduolError> {
        self.inner.list_sessions().await
    }

    pub async fn create_empty_session(
        &self,
        name: &str,
        mode: &str,
        provider_id: &str,
        model_id: &str,
    ) -> Result<romduol_types::store::SessionRow, RomduolError> {
        self.inner.create_empty_session(name, mode, provider_id, model_id).await
    }
}