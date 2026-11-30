//! Background Update Service
//!
//! This module provides a background service that periodically checks for updates
//! and notifies the user via the IPC interface.

use crate::{UpdateChecker, UpdateCheckerConfig, UpdateManager, UpdateConfig, UpdateProgress, UpdateStatus, UpdateChannel};
use anyhow::Result;
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use tokio::time::{interval, Duration};
use tracing::{debug, info, warn, error};

/// Update notification sent to UI
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UpdateNotification {
    pub update_available: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub channel: UpdateChannel,
    pub release_notes: Option<String>,
    pub download_url: Option<String>,
    pub assets: Vec<crate::ReleaseAsset>,
    pub checked_at: chrono::DateTime<chrono::Utc>,
}

/// IPC method for update notifications
pub const IPC_UPDATE_NOTIFICATION: &str = "update.notification";

/// Background update service
pub struct UpdateService {
    checker: UpdateChecker,
    manager: UpdateManager,
    config: UpdateServiceConfig,
    sender: mpsc::UnboundedSender<UpdateNotification>,
    running: Arc<RwLock<bool>>,
}

/// Configuration for the update service
#[derive(Debug, Clone)]
pub struct UpdateServiceConfig {
    /// Check interval in hours
    pub check_interval_hours: u32,
    /// Check on startup
    pub check_on_startup: bool,
    /// Only notify on new versions (not every check)
    pub notify_only_on_new: bool,
    /// Auto-download updates in background
    pub auto_download: bool,
    /// Auto-apply updates (requires restart)
    pub auto_apply: bool,
    /// Update channel
    pub channel: UpdateChannel,
}

impl Default for UpdateServiceConfig {
    fn default() -> Self {
        Self {
            check_interval_hours: 24,
            check_on_startup: true,
            notify_only_on_new: true,
            auto_download: false,
            auto_apply: false,
            channel: UpdateChannel::Stable,
        }
    }
}

impl UpdateService {
    /// Create a new update service
    pub fn new(
        checker_config: UpdateCheckerConfig,
        updater_config: UpdateConfig,
        service_config: UpdateServiceConfig,
    ) -> Result<(Self, mpsc::UnboundedReceiver<UpdateNotification>)> {
        let checker = UpdateChecker::new(checker_config)?;
        let manager = UpdateManager::new(UpdateCheckerConfig::default(), updater_config)?;

        let (sender, receiver) = mpsc::unbounded_channel();

        let service = Self {
            checker,
            manager,
            config: service_config,
            sender,
            running: Arc::new(RwLock::new(false)),
        };

        Ok((service, receiver))
    }

    /// Start the background update service
    pub async fn start(&self) {
        let mut running = self.running.write().await;
        if *running {
            warn!("Update service already running");
            return;
        }
        *running = true;
        drop(running);

        info!("Starting background update service");

        // Check on startup if configured
        if self.config.check_on_startup {
            if let Err(e) = self.check_and_notify().await {
                error!("Startup update check failed: {}", e);
            }
        }

        // Spawn periodic check task
        let checker = self.checker.clone();
        let manager = self.manager.clone();
        let sender = self.sender.clone();
        let config = self.config.clone();
        let running = self.running.clone();

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(config.check_interval_hours as u64 * 3600));

            loop {
                interval.tick().await;

                let is_running = *running.read().await;
                if !is_running {
                    break;
                }

                if let Err(e) = Self::periodic_check(&checker, &manager, &sender, &config).await {
                    error!("Periodic update check failed: {}", e);
                }
            }

            info!("Update service stopped");
        });
    }

    /// Stop the background update service
    pub async fn stop(&self) {
        let mut running = self.running.write().await;
        *running = false;
        info!("Update service stop requested");
    }

    /// Perform a single update check and notify if needed
    async fn check_and_notify(&self) -> Result<()> {
        Self::periodic_check(&self.checker, &self.manager, &self.sender, &self.config).await
    }

    /// Periodic check logic
    async fn periodic_check(
        checker: &UpdateChecker,
        manager: &UpdateManager,
        sender: &mpsc::UnboundedSender<UpdateNotification>,
        config: &UpdateServiceConfig,
    ) -> Result<()> {
        debug!("Performing periodic update check");

        // Check for updates
        let release = match checker.check_for_updates().await {
            Ok(Some(release)) => release,
            Ok(None) => {
                debug!("No updates available");
                // Still notify if configured to show "up to date"
                if !config.notify_only_on_new {
                    let notification = UpdateNotification {
                        update_available: false,
                        current_version: env!("CARGO_PKG_VERSION").to_string(),
                        latest_version: None,
                        channel: config.channel,
                        release_notes: None,
                        download_url: None,
                        assets: vec![],
                        checked_at: chrono::Utc::now(),
                    };
                    let _ = sender.send(notification);
                }
                return Ok(());
            }
            Err(e) => {
                warn!("Update check failed: {}", e);
                return Err(e);
            }
        };

        info!("Update found: {}", release.version);

        // Optionally auto-download
        if config.auto_download {
            debug!("Auto-downloading update...");
            if let Err(e) = manager.updater.prepare_update(&release).await {
                error!("Auto-download failed: {}", e);
            }
        }

        // Create notification
        let notification = UpdateNotification {
            update_available: true,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            latest_version: Some(release.version.clone()),
            channel: release.channel,
            release_notes: Some(release.body.clone()),
            download_url: Some(release.html_url.clone()),
            assets: release.assets.clone(),
            checked_at: chrono::Utc::now(),
        };

        // Send notification
        if let Err(e) = sender.send(notification) {
            warn!("Failed to send update notification: {}", e);
        }

        Ok(())
    }

    /// Manually trigger an update check
    pub async fn trigger_check(&self) -> Result<()> {
        self.check_and_notify().await
    }

    /// Get current update progress
    pub async fn progress(&self) -> UpdateProgress {
        self.manager.progress().await
    }

    /// Apply pending update
    pub async fn apply_update(&self) -> Result<()> {
        if let Some(release) = self.checker.check_for_updates().await? {
            self.manager.apply_pending(&release).await
        } else {
            anyhow::bail!("No update available to apply")
        }
    }

    /// Rollback update
    pub async fn rollback(&self) -> Result<()> {
        self.manager.rollback().await
    }

    /// Update service configuration
    pub fn set_config(&mut self, config: UpdateServiceConfig) {
        self.config = config;

        // Update checker config
        let mut checker_config = self.checker.config().clone();
        checker_config.channel = config.channel;
        checker_config.check_interval_hours = config.check_interval_hours;
        self.checker.set_config(checker_config);
    }

    /// Get service configuration
    pub fn config(&self) -> &UpdateServiceConfig {
        &self.config
    }
}

/// IPC handler methods for update service
pub mod ipc_methods {
    use super::*;
    use crate::update_checker::UpdateCheckerConfig;
    use crate::updater::UpdateConfig;
    use romduol_ipc::{IpcHandler, JsonRpcError, JsonRpcErrorCode};
    use serde_json::Value;
    use std::sync::Arc;
    use tokio::sync::RwLock;

    /// Update service IPC state
    pub struct UpdateIpcState {
        pub service: Arc<RwLock<Option<UpdateService>>>,
        pub notification_receiver: Arc<RwLock<Option<tokio::sync::mpsc::UnboundedReceiver<UpdateNotification>>>>,
    }

    impl Default for UpdateIpcState {
        fn default() -> Self {
            Self {
                service: Arc::new(RwLock::new(None)),
                notification_receiver: Arc::new(RwLock::new(None)),
            }
        }
    }

    /// Initialize update service
    pub async fn init_update_service(
        state: &UpdateIpcState,
        checker_config: UpdateCheckerConfig,
        updater_config: UpdateConfig,
        service_config: UpdateServiceConfig,
    ) -> Result<(), JsonRpcError> {
        let (service, receiver) = UpdateService::new(checker_config, updater_config, service_config)
            .map_err(|e| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: e.to_string(),
                data: None,
            })?;

        *state.service.write().await = Some(service);
        *state.notification_receiver.write().await = Some(receiver);

        // Start the service
        if let Some(svc) = state.service.read().await.as_ref() {
            svc.start().await;
        }

        Ok(())
    }

    /// Check for updates manually
    pub async fn check_updates(state: &UpdateIpcState) -> Result<Value, JsonRpcError> {
        let service = state.service.read().await;
        let service = service.as_ref()
            .ok_or_else(|| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: "Update service not initialized".to_string(),
                data: None,
            })?;

        service.trigger_check().await
            .map_err(|e| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: e.to_string(),
                data: None,
            })?;

        Ok(serde_json::json!({ "success": true }))
    }

    /// Get update status
    pub async fn get_update_status(state: &UpdateIpcState) -> Result<Value, JsonRpcError> {
        let service = state.service.read().await;
        let service = service.as_ref()
            .ok_or_else(|| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: "Update service not initialized".to_string(),
                data: None,
            })?;

        let progress = service.progress().await;
        Ok(serde_json::to_value(progress).unwrap())
    }

    /// Apply pending update
    pub async fn apply_update(state: &UpdateIpcState) -> Result<Value, JsonRpcError> {
        let service = state.service.read().await;
        let service = service.as_ref()
            .ok_or_else(|| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: "Update service not initialized".to_string(),
                data: None,
            })?;

        service.apply_update().await
            .map_err(|e| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: e.to_string(),
                data: None,
            })?;

        Ok(serde_json::json!({ "success": true }))
    }

    /// Rollback update
    pub async fn rollback_update(state: &UpdateIpcState) -> Result<Value, JsonRpcError> {
        let service = state.service.read().await;
        let service = service.as_ref()
            .ok_or_else(|| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: "Update service not initialized".to_string(),
                data: None,
            })?;

        service.rollback().await
            .map_err(|e| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: e.to_string(),
                data: None,
            })?;

        Ok(serde_json::json!({ "success": true }))
    }

    /// Get pending notifications
    pub async fn get_notifications(state: &UpdateIpcState) -> Result<Value, JsonRpcError> {
        let mut receiver = state.notification_receiver.write().await;
        let receiver = receiver.as_mut()
            .ok_or_else(|| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: "Update service not initialized".to_string(),
                data: None,
            })?;

        let mut notifications = Vec::new();
        while let Ok(notification) = receiver.try_recv() {
            notifications.push(notification);
        }

        Ok(serde_json::to_value(notifications).unwrap())
    }

    /// Update service configuration
    pub async fn set_update_config(
        state: &UpdateIpcState,
        params: Value,
    ) -> Result<Value, JsonRpcError> {
        let service = state.service.read().await;
        let service = service.as_ref()
            .ok_or_else(|| JsonRpcError {
                code: JsonRpcErrorCode::InternalError as i32,
                message: "Update service not initialized".to_string(),
                data: None,
            })?;

        #[derive(serde::Deserialize)]
        struct ConfigParams {
            check_interval_hours: Option<u32>,
            check_on_startup: Option<bool>,
            notify_only_on_new: Option<bool>,
            auto_download: Option<bool>,
            auto_apply: Option<bool>,
            channel: Option<String>,
        }

        let config_params: ConfigParams = serde_json::from_value(params)
            .map_err(|e| JsonRpcError {
                code: JsonRpcErrorCode::InvalidParams as i32,
                message: e.to_string(),
                data: None,
            })?;

        let mut current_config = service.config().clone();

        if let Some(v) = config_params.check_interval_hours {
            current_config.check_interval_hours = v;
        }
        if let Some(v) = config_params.check_on_startup {
            current_config.check_on_startup = v;
        }
        if let Some(v) = config_params.notify_only_on_new {
            current_config.notify_only_on_new = v;
        }
        if let Some(v) = config_params.auto_download {
            current_config.auto_download = v;
        }
        if let Some(v) = config_params.auto_apply {
            current_config.auto_apply = v;
        }
        if let Some(v) = config_params.channel {
            current_config.channel = match v.as_str() {
                "stable" => UpdateChannel::Stable,
                "beta" => UpdateChannel::Beta,
                "nightly" => UpdateChannel::Nightly,
                _ => current_config.channel,
            };
        }

        drop(service); // Release lock before mutating
        let mut service = state.service.write().await;
        if let Some(svc) = service.as_mut() {
            svc.set_config(current_config);
        }

        Ok(serde_json::json!({ "success": true }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_update_service_config_default() {
        let config = UpdateServiceConfig::default();
        assert_eq!(config.check_interval_hours, 24);
        assert!(config.check_on_startup);
        assert!(config.notify_only_on_new);
        assert!(!config.auto_download);
        assert!(!config.auto_apply);
        assert_eq!(config.channel, UpdateChannel::Stable);
    }
}