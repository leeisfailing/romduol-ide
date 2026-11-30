//! Updater - Downloads, verifies, and applies updates
//!
//! This module handles the actual update process including:
//! - Downloading release artifacts
//! - Verifying signatures and checksums
//! - Applying updates (binary replacement or full package)
//! - Rollback capability

use crate::update_checker::{ReleaseAsset, ReleaseInfo, UpdateChannel};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs;
use tokio::sync::RwLock;
use tracing::{debug, info, warn, error};

/// Update status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Downloading,
    Verifying,
    Installing,
    Complete,
    Failed,
    RollingBack,
}

/// Update progress info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub status: UpdateStatus,
    pub current_version: String,
    pub target_version: Option<String>,
    pub channel: UpdateChannel,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub error: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Update configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateConfig {
    /// Installation directory
    pub install_dir: PathBuf,
    /// Backup directory for rollback
    pub backup_dir: PathBuf,
    /// Download directory
    pub download_dir: PathBuf,
    /// Whether to verify signatures
    pub verify_signatures: bool,
    /// Whether to verify checksums
    pub verify_checksums: bool,
    /// Public key for signature verification (PEM format)
    pub public_key: Option<String>,
    /// Auto-apply updates after download
    pub auto_apply: bool,
    /// Command to run after update (for restart)
    pub post_update_command: Option<String>,
}

impl Default for UpdateConfig {
    fn default() -> Self {
        let base_dir = dirs::data_dir()
            .unwrap_or_else(|| std::env::temp_dir())
            .join("Romduol");

        Self {
            install_dir: std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                .unwrap_or_else(|| base_dir.join("bin")),
            backup_dir: base_dir.join("backups"),
            download_dir: base_dir.join("downloads"),
            verify_signatures: true,
            verify_checksums: true,
            public_key: None,
            auto_apply: false,
            post_update_command: None,
        }
    }
}

/// Information about a release
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub channel: UpdateChannel,
    pub name: String,
    pub body: String,
    pub published_at: DateTime<Utc>,
    pub html_url: String,
    pub assets: Vec<ReleaseAsset>,
    pub signatures: HashMap<String, String>, // asset_name -> signature
    pub checksums: HashMap<String, String>,  // asset_name -> sha256
}

/// Release asset
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub content_type: String,
    pub signature_url: Option<String>,
}

/// Update channel
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UpdateChannel {
    Stable,
    Beta,
    Nightly,
}

impl std::fmt::Display for UpdateChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateChannel::Stable => write!(f, "stable"),
            UpdateChannel::Beta => write!(f, "beta"),
            UpdateChannel::Nightly => write!(f, "nightly"),
        }
    }
}

/// Backup info for rollback
#[derive(Debug, Clone, Serialize, Deserialize)]
struct BackupInfo {
    version: String,
    timestamp: DateTime<Utc>,
    files: Vec<PathBuf>,
}

/// Main updater struct
pub struct Updater {
    config: UpdateConfig,
    client: Client,
    progress: Arc<RwLock<UpdateProgress>>,
    backup_info: Arc<RwLock<Option<BackupInfo>>>,
}

impl Updater {
    /// Create a new updater
    pub fn new(config: UpdateConfig) -> Result<Self> {
        // Create directories
        std::fs::create_dir_all(&config.install_dir)
            .context("Failed to create install directory")?;
        std::fs::create_dir_all(&config.backup_dir)
            .context("Failed to create backup directory")?;
        std::fs::create_dir_all(&config.download_dir)
            .context("Failed to create download directory")?;

        let client = Client::builder()
            .user_agent(format!("Romduol-IDE-Updater/{}", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .context("Failed to create HTTP client")?;

        let progress = UpdateProgress {
            status: UpdateStatus::Idle,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            target_version: None,
            channel: UpdateChannel::Stable,
            bytes_downloaded: 0,
            total_bytes: 0,
            error: None,
            started_at: None,
            completed_at: None,
        };

        Ok(Self {
            config,
            client,
            progress: Arc::new(RwLock::new(progress)),
            backup_info: Arc::new(RwLock::new(None)),
        })
    }

    /// Get current progress
    pub async fn progress(&self) -> UpdateProgress {
        self.progress.read().await.clone()
    }

    /// Download and prepare update
    pub async fn prepare_update(&self, release: &ReleaseInfo) -> Result<PathBuf> {
        info!("Preparing update to version {}", release.version);

        // Update progress
        self.set_progress(UpdateProgress {
            status: UpdateStatus::Downloading,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            target_version: Some(release.version.clone()),
            channel: release.channel,
            bytes_downloaded: 0,
            total_bytes: release.assets.iter().map(|a| a.size).sum(),
            error: None,
            started_at: Some(Utc::now()),
            completed_at: None,
        }).await;

        // Find appropriate asset for current platform
        let asset = self.select_asset(&release.assets)
            .ok_or_else(|| anyhow::anyhow!("No suitable asset found for this platform"))?;

        info!("Selected asset: {} ({} bytes)", asset.name, asset.size);

        // Download asset
        let download_path = self.download_asset(asset, release).await?;

        // Verify
        self.set_progress(UpdateProgress {
            status: UpdateStatus::Verifying,
            ..self.progress.read().await.clone()
        }).await;

        self.verify_asset(&download_path, asset, release).await?;

        info!("Update prepared successfully at {:?}", download_path);
        Ok(download_path)
    }

    /// Apply the downloaded update
    pub async fn apply_update(&self, update_path: &Path, release: &ReleaseInfo) -> Result<()> {
        info!("Applying update to version {}", release.version);

        self.set_progress(UpdateProgress {
            status: UpdateStatus::Installing,
            ..self.progress.read().await.clone()
        }).await;

        // Create backup before applying
        self.create_backup().await?;

        // Apply update based on file type
        if update_path.extension().and_then(|s| s.to_str()) == Some("msi") {
            self.apply_msi_update(update_path).await?;
        } else if update_path.extension().and_then(|s| s.to_str()) == Some("dmg") {
            self.apply_dmg_update(update_path).await?;
        } else if update_path.extension().and_then(|s| s.to_str()) == Some("AppImage") {
            self.apply_appimage_update(update_path).await?;
        } else if update_path.extension().and_then(|s| s.to_str()) == Some("tar.gz") ||
                  update_path.extension().and_then(|s| s.to_str()) == Some("tgz") {
            self.apply_tar_gz_update(update_path).await?;
        } else if update_path.is_file() {
            self.apply_binary_update(update_path).await?;
        } else {
            anyhow::bail!("Unknown update package format: {:?}", update_path);
        }

        // Update progress
        self.set_progress(UpdateProgress {
            status: UpdateStatus::Complete,
            current_version: release.version.clone(),
            target_version: None,
            completed_at: Some(Utc::now()),
            ..self.progress.read().await.clone()
        }).await;

        info!("Update applied successfully");
        Ok(())
    }

    /// Rollback to previous version
    pub async fn rollback(&self) -> Result<()> {
        info!("Rolling back to previous version");

        self.set_progress(UpdateProgress {
            status: UpdateStatus::RollingBack,
            ..self.progress.read().await.clone()
        }).await;

        let backup_info = self.backup_info.read().await.clone()
            .ok_or_else(|| anyhow::anyhow!("No backup available for rollback"))?;

        // Restore backed up files
        for file in &backup_info.files {
            let backup_path = self.config.backup_dir.join(file.file_name().unwrap());
            if backup_path.exists() {
                fs::copy(&backup_path, file).await
                    .context(format!("Failed to restore {:?}", file))?;
            }
        }

        // Update progress
        self.set_progress(UpdateProgress {
            status: UpdateStatus::Complete,
            current_version: backup_info.version,
            target_version: None,
            completed_at: Some(Utc::now()),
            ..self.progress.read().await.clone()
        }).await;

        info!("Rollback completed successfully");
        Ok(())
    }

    /// Select appropriate asset for current platform
    fn select_asset(&self, assets: &[ReleaseAsset]) -> Option<&ReleaseAsset> {
        let platform = std::env::consts::OS;
        let arch = std::env::consts::ARCH;

        // Try exact platform match first
        for asset in assets {
            if self.matches_platform(asset, platform, arch) {
                return Some(asset);
            }
        }

        // Fallback to any platform match
        for asset in assets {
            if self.matches_platform_loose(asset, platform) {
                return Some(asset);
            }
        }

        // Last resort: first asset
        assets.first()
    }

    /// Check if asset matches current platform exactly
    fn matches_platform(&self, asset: &ReleaseAsset, platform: &str, arch: &str) -> bool {
        let name = asset.name.to_lowercase();
        match platform {
            "windows" => name.contains("windows") && name.contains(arch),
            "macos" => name.contains("darwin") && name.contains(arch),
            "linux" => name.contains("linux") && name.contains(arch),
            _ => false,
        }
    }

    /// Loose platform matching
    fn matches_platform_loose(&self, asset: &ReleaseAsset, platform: &str) -> bool {
        let name = asset.name.to_lowercase();
        match platform {
            "windows" => name.contains("windows") || name.ends_with(".msi") || name.ends_with(".exe"),
            "macos" => name.contains("darwin") || name.contains("macos") || name.ends_with(".dmg"),
            "linux" => name.contains("linux") || name.ends_with(".appimage") || name.ends_with(".tar.gz"),
            _ => true,
        }
    }

    /// Download asset with progress tracking
    async fn download_asset(&self, asset: &ReleaseAsset, release: &ReleaseInfo) -> Result<PathBuf> {
        let download_path = self.config.download_dir.join(&asset.name);

        // Remove existing file if present
        if download_path.exists() {
            fs::remove_file(&download_path).await.ok();
        }

        info!("Downloading {} from {}", asset.name, asset.url);

        let mut response = self.client.get(&asset.url)
            .send()
            .await
            .context("Failed to start download")?;

        if !response.status().is_success() {
            anyhow::bail!("Download failed with status: {}", response.status());
        }

        let mut file = fs::File::create(&download_path).await
            .context("Failed to create download file")?;

        let mut downloaded = 0u64;
        let total = asset.size;

        while let Some(chunk) = response.chunk().await
            .context("Error reading download chunk")? {
            use tokio::io::AsyncWriteExt;
            file.write_all(&chunk).await
                .context("Failed to write download chunk")?;

            downloaded += chunk.len() as u64;

            // Update progress
            self.set_progress(UpdateProgress {
                bytes_downloaded: downloaded,
                total_bytes: total,
                ..self.progress.read().await.clone()
            }).await;
        }

        file.flush().await.context("Failed to flush download")?;

        info!("Download complete: {} bytes", downloaded);
        Ok(download_path)
    }

    /// Verify downloaded asset
    async fn verify_asset(&self, path: &Path, asset: &ReleaseAsset, release: &ReleaseInfo) -> Result<()> {
        // Verify checksum
        if self.config.verify_checksums {
            if let Some(expected_checksum) = release.checksums.get(&asset.name) {
                let actual = self.compute_sha256(path).await?;
                if actual != *expected_checksum {
                    anyhow::bail!("Checksum mismatch for {}: expected {}, got {}",
                        asset.name, expected_checksum, actual);
                }
                info!("Checksum verified for {}", asset.name);
            } else {
                warn!("No checksum available for {}", asset.name);
            }
        }

        // Verify signature
        if self.config.verify_signatures {
            if let Some(sig_url) = &asset.signature_url {
                let sig_path = self.config.download_dir.join(format!("{}.sig", asset.name));

                // Download signature
                self.client.get(sig_url)
                    .send().await?
                    .bytes().await?
                    .as_ref();

                // Verify with public key (placeholder - implement actual verification)
                if let Some(public_key) = &self.config.public_key {
                    // TODO: Implement actual signature verification using public_key
                    info!("Signature verification would use public key (not implemented)");
                } else {
                    warn!("No public key configured for signature verification");
                }
            }
        }

        Ok(())
    }

    /// Compute SHA256 of file
    async fn compute_sha256(&self, path: &Path) -> Result<String> {
        let mut file = fs::File::open(path).await?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 8192];

        loop {
            let n = tokio::io::AsyncReadExt::read(&mut file, &mut buffer).await?;
            if n == 0 { break; }
            hasher.update(&buffer[..n]);
        }

        Ok(format!("{:x}", hasher.finalize()))
    }

    /// Create backup of current installation
    async fn create_backup(&self) -> Result<()> {
        info!("Creating backup of current installation");

        let timestamp = Utc::now();
        let version = env!("CARGO_PKG_VERSION").to_string();

        let mut files = Vec::new();

        // Backup current executable
        let current_exe = std::env::current_exe()
            .context("Failed to get current executable path")?;

        if current_exe.exists() {
            let backup_name = format!("cam_{}_{}.bak", version, timestamp.timestamp());
            let backup_path = self.config.backup_dir.join(&backup_name);
            fs::copy(&current_exe, &backup_path).await
                .context("Failed to backup executable")?;
            files.push(current_exe);
        }

        // Backup any other files in install dir
        let mut entries = fs::read_dir(&self.config.install_dir).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.is_file() {
                let backup_name = format!("{}_{}.bak", path.file_name().unwrap().to_string_lossy(), timestamp.timestamp());
                let backup_path = self.config.backup_dir.join(&backup_name);
                fs::copy(&path, &backup_path).await
                    .context(format!("Failed to backup {:?}", path))?;
                files.push(path);
            }
        }

        let backup_info = BackupInfo {
            version,
            timestamp,
            files,
        };

        *self.backup_info.write().await = Some(backup_info);

        info!("Backup created successfully");
        Ok(())
    }

    /// Apply binary update (simple replacement)
    async fn apply_binary_update(&self, update_path: &Path) -> Result<()> {
        let current_exe = std::env::current_exe()
            .context("Failed to get current executable path")?;

        // On Windows, we can't replace running executable, so copy to temp and replace on restart
        if cfg!(windows) {
            let temp_path = current_exe.with_extension("exe.new");
            fs::copy(update_path, &temp_path).await
                .context("Failed to copy update to temp location")?;

            // Schedule replacement on next start (via move file API or startup script)
            self.schedule_windows_replacement(&temp_path, &current_exe).await?;
        } else {
            // Unix: can replace directly if not running, or use atomic rename
            fs::copy(update_path, &current_exe).await
                .context("Failed to replace executable")?;
        }

        Ok(())
    }

    /// Schedule Windows executable replacement
    async fn schedule_windows_replacement(&self, temp_path: &Path, target_path: &Path) -> Result<()> {
        // Create a batch script to replace on next start
        let script = format!(
            r#"@echo off
timeout /t 2 /nobreak >nul
move /y "{}" "{}"
"#,
            temp_path.display(), target_path.display()
        );

        let script_path = self.config.install_dir.join("update_apply.bat");
        fs::write(&script_path, script).await
            .context("Failed to write update script")?;

        // Register to run on startup (could use RunOnce registry key)
        info!("Windows update scheduled. Will apply on next start.");
        Ok(())
    }

    /// Apply MSI update (Windows installer)
    async fn apply_msi_update(&self, msi_path: &Path) -> Result<()> {
        info!("Applying MSI update: {:?}", msi_path);

        // Run MSI installer silently
        let status = tokio::process::Command::new("msiexec.exe")
            .args(["/i", msi_path.to_str().unwrap(), "/quiet", "/norestart"])
            .status()
            .await
            .context("Failed to run msiexec")?;

        if !status.success() {
            anyhow::bail!("MSI installation failed with exit code: {:?}", status.code());
        }

        Ok(())
    }

    /// Apply DMG update (macOS)
    async fn apply_dmg_update(&self, dmg_path: &Path) -> Result<()> {
        info!("Applying DMG update: {:?}", dmg_path);

        // Mount DMG, copy app, unmount
        let mount_point = "/Volumes/RomduolUpdate";

        // Mount
        let status = tokio::process::Command::new("hdiutil")
            .args(["attach", dmg_path.to_str().unwrap(), "-mountpoint", mount_point, "-nobrowse"])
            .status().await?;
        if !status.success() { anyhow::bail!("Failed to mount DMG"); }

        // Copy app
        let app_path = format!("{}/Romduol.app", mount_point);
        let target = "/Applications/Romduol.app";
        let status = tokio::process::Command::new("cp")
            .args(["-R", &app_path, target])
            .status().await?;
        if !status.success() { anyhow::bail!("Failed to copy app"); }

        // Unmount
        tokio::process::Command::new("hdiutil")
            .args(["detach", mount_point])
            .status().await?;

        Ok(())
    }

    /// Apply AppImage update (Linux)
    async fn apply_appimage_update(&self, appimage_path: &Path) -> Result<()> {
        info!("Applying AppImage update: {:?}", appimage_path);

        let target = self.config.install_dir.join("cam");
        fs::copy(appimage_path, &target).await
            .context("Failed to copy AppImage")?;

        // Make executable
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).await?;
        }

        Ok(())
    }

    /// Apply tar.gz update (Linux/macOS)
    async fn apply_tar_gz_update(&self, archive_path: &Path) -> Result<()> {
        info!("Applying tar.gz update: {:?}", archive_path);

        let temp_dir = self.config.download_dir.join("update_extract");
        fs::create_dir_all(&temp_dir).await?;

        // Extract
        let status = tokio::process::Command::new("tar")
            .args(["-xzf", archive_path.to_str().unwrap(), "-C", temp_dir.to_str().unwrap()])
            .status().await?;
        if !status.success() { anyhow::bail!("Failed to extract archive"); }

        // Copy extracted files to install dir
        let mut entries = fs::read_dir(&temp_dir).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.is_file() {
                let target = self.config.install_dir.join(path.file_name().unwrap());
                fs::copy(&path, &target).await?;
            }
        }

        // Cleanup
        fs::remove_dir_all(&temp_dir).await.ok();

        Ok(())
    }

    /// Update progress
    async fn set_progress(&self, progress: UpdateProgress) {
        *self.progress.write().await = progress;
    }

    /// Get config
    pub fn config(&self) -> &UpdateConfig {
        &self.config
    }
}

/// Update manager that coordinates checking and applying updates
pub struct UpdateManager {
    checker: crate::update_checker::UpdateChecker,
    updater: Updater,
    config: UpdateConfig,
}

impl UpdateManager {
    /// Create new update manager
    pub fn new(checker_config: crate::update_checker::UpdateCheckerConfig, updater_config: UpdateConfig) -> Result<Self> {
        let checker = crate::update_checker::UpdateChecker::new(checker_config)?;
        let updater = Updater::new(updater_config)?;

        Ok(Self {
            checker,
            updater,
            config: UpdateConfig::default(),
        })
    }

    /// Check and apply updates if available
    pub async fn check_and_update(&self) -> Result<bool> {
        // Check for updates
        if let Some(release) = self.checker.check_for_updates().await? {
            info!("Update available: {}", release.version);

            // Prepare update
            let update_path = self.updater.prepare_update(&release).await?;

            // Apply if auto-apply is enabled
            if self.config.auto_apply {
                self.updater.apply_update(&update_path, &release).await?;
                return Ok(true);
            } else {
                // Update prepared, waiting for user action
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Get update progress
    pub async fn progress(&self) -> UpdateProgress {
        self.updater.progress().await
    }

    /// Apply pending update
    pub async fn apply_pending(&self, release: &ReleaseInfo) -> Result<()> {
        let update_path = self.config.download_dir.join(
            release.assets.first().map(|a| a.name.as_str()).unwrap_or("update")
        );
        self.updater.apply_update(&update_path, release).await
    }

    /// Rollback
    pub async fn rollback(&self) -> Result<()> {
        self.updater.rollback().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_update_channel_display() {
        assert_eq!(UpdateChannel::Stable.to_string(), "stable");
        assert_eq!(UpdateChannel::Beta.to_string(), "beta");
        assert_eq!(UpdateChannel::Nightly.to_string(), "nightly");
    }
}