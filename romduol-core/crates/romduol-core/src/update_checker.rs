//! Update Checker - Polls GitHub releases API for new versions
//!
//! This module handles checking for updates from GitHub releases,
//! supporting stable, beta, and nightly channels.

use crate::updater::{ReleaseAsset, ReleaseInfo, UpdateChannel, UpdateConfig};
use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

/// GitHub API response for a release
#[derive(Debug, Clone, Deserialize, Serialize)]
struct GitHubRelease {
    tag_name: String,
    name: String,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    created_at: DateTime<Utc>,
    published_at: DateTime<Utc>,
    assets: Vec<GitHubAsset>,
    html_url: String,
}

/// GitHub release asset
#[derive(Debug, Clone, Deserialize, Serialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    content_type: String,
    updated_at: DateTime<Utc>,
}

/// Cached release info for offline/fallback use
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedReleaseInfo {
    channel: UpdateChannel,
    release: ReleaseInfo,
    checked_at: DateTime<Utc>,
}

/// Configuration for update checking
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckerConfig {
    /// GitHub repository owner
    pub repo_owner: String,
    /// GitHub repository name
    pub repo_name: String,
    /// GitHub API token (optional, for higher rate limits)
    pub github_token: Option<String>,
    /// Current version of the application
    pub current_version: String,
    /// Update channel
    pub channel: UpdateChannel,
    /// Check interval in hours
    pub check_interval_hours: u32,
    /// Whether to check on startup
    pub check_on_startup: bool,
    /// Cache directory for release info
    pub cache_dir: std::path::PathBuf,
}

impl Default for UpdateCheckerConfig {
    fn default() -> Self {
        Self {
            repo_owner: "romduol-ide".to_string(),
            repo_name: "romduol".to_string(),
            github_token: None,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            channel: UpdateChannel::Stable,
            check_interval_hours: 24,
            check_on_startup: true,
            cache_dir: dirs::cache_dir()
                .unwrap_or_else(|| std::env::temp_dir())
                .join("Romduol")
                .join("updates"),
        }
    }
}

/// Update checker that polls GitHub releases
pub struct UpdateChecker {
    config: UpdateCheckerConfig,
    client: Client,
    cache: Arc<RwLock<HashMap<UpdateChannel, CachedReleaseInfo>>>,
}

impl UpdateChecker {
    /// Create a new update checker
    pub fn new(config: UpdateCheckerConfig) -> Result<Self> {
        // Ensure cache directory exists
        std::fs::create_dir_all(&config.cache_dir)
            .context("Failed to create update cache directory")?;

        let client = Client::builder()
            .user_agent(format!("Romduol-IDE/{}", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .context("Failed to create HTTP client")?;

        Ok(Self {
            config,
            client,
            cache: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    /// Check for updates on the configured channel
    pub async fn check_for_updates(&self) -> Result<Option<ReleaseInfo>> {
        info!("Checking for updates on channel: {:?}", self.config.channel);

        // Try to load from cache first
        if let Some(cached) = self.load_from_cache().await? {
            if !self.is_cache_stale(&cached) {
                debug!("Using cached release info");
                return Ok(Some(cached.release));
            }
        }

        // Fetch from GitHub
        let release = self.fetch_latest_release().await?;

        // Cache the result
        self.save_to_cache(&release).await?;

        // Compare versions
        if self.is_newer_version(&release) {
            info!("Update available: {} -> {}", self.config.current_version, release.version);
            Ok(Some(release))
        } else {
            info!("Already on latest version: {}", self.config.current_version);
            Ok(None)
        }
    }

    /// Check for updates on a specific channel
    pub async fn check_channel(&self, channel: UpdateChannel) -> Result<Option<ReleaseInfo>> {
        let mut config = self.config.clone();
        config.channel = channel;
        let checker = Self::new(config)?;
        checker.check_for_updates().await
    }

    /// Get all available releases for all channels
    pub async fn check_all_channels(&self) -> Result<HashMap<UpdateChannel, Option<ReleaseInfo>>> {
        let mut results = HashMap::new();

        for channel in [UpdateChannel::Stable, UpdateChannel::Beta, UpdateChannel::Nightly] {
            match self.check_channel(channel).await {
                Ok(release) => {
                    results.insert(channel, release);
                }
                Err(e) => {
                    warn!("Failed to check channel {:?}: {}", channel, e);
                    results.insert(channel, None);
                }
            }
        }

        Ok(results)
    }

    /// Fetch latest release from GitHub API
    async fn fetch_latest_release(&self) -> Result<ReleaseInfo> {
        let url = match self.config.channel {
            UpdateChannel::Stable => {
                format!(
                    "https://api.github.com/repos/{}/{}/releases/latest",
                    self.config.repo_owner, self.config.repo_name
                )
            }
            UpdateChannel::Beta => {
                format!(
                    "https://api.github.com/repos/{}/{}/releases?per_page=10",
                    self.config.repo_owner, self.config.repo_name
                )
            }
            UpdateChannel::Nightly => {
                format!(
                    "https://api.github.com/repos/{}/{}/releases?per_page=10",
                    self.config.repo_owner, self.config.repo_name
                )
            }
        };

        let mut request = self.client.get(&url);

        if let Some(token) = &self.config.github_token {
            request = request.bearer_auth(token);
        }

        let response = request
            .send()
            .await
            .context("Failed to send request to GitHub API")?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            anyhow::bail!("GitHub API error {}: {}", status, text);
        }

        let releases: Vec<GitHubRelease> = response.json().await
            .context("Failed to parse GitHub API response")?;

        let release = match self.config.channel {
            UpdateChannel::Stable => {
                releases.into_iter().next()
                    .ok_or_else(|| anyhow::anyhow!("No releases found"))?
            }
            UpdateChannel::Beta => {
                releases.into_iter()
                    .find(|r| r.prerelease && !r.draft && r.tag_name.contains("beta"))
                    .ok_or_else(|| anyhow::anyhow!("No beta releases found"))?
            }
            UpdateChannel::Nightly => {
                releases.into_iter()
                    .find(|r| r.prerelease && !r.draft && (r.tag_name.contains("nightly") || r.tag_name.contains("dev")))
                    .ok_or_else(|| anyhow::anyhow!("No nightly releases found"))?
            }
        };

        self.parse_release(&release)
    }

    /// Parse GitHub release into our ReleaseInfo
    fn parse_release(&self, gh_release: &GitHubRelease) -> Result<ReleaseInfo> {
        let version = gh_release.tag_name.trim_start_matches('v').to_string();

        let mut assets = Vec::new();
        for asset in &gh_release.assets {
            // Only include relevant assets
            if self.is_relevant_asset(&asset.name) {
                assets.push(ReleaseAsset {
                    name: asset.name.clone(),
                    url: asset.browser_download_url.clone(),
                    size: asset.size,
                    content_type: asset.content_type.clone(),
                    signature_url: self.get_signature_url(&asset.browser_download_url),
                });
            }
        }

        // Determine channel from tag
        let channel = if gh_release.tag_name.contains("nightly") || gh_release.tag_name.contains("dev") {
            UpdateChannel::Nightly
        } else if gh_release.prerelease || gh_release.tag_name.contains("beta") || gh_release.tag_name.contains("rc") {
            UpdateChannel::Beta
        } else {
            UpdateChannel::Stable
        };

        Ok(ReleaseInfo {
            version,
            channel,
            name: gh_release.name.clone(),
            body: gh_release.body.clone().unwrap_or_default(),
            published_at: gh_release.published_at,
            html_url: gh_release.html_url.clone(),
            assets,
            signatures: HashMap::new(), // Will be populated separately
            checksums: HashMap::new(),  // Will be populated separately
        })
    }

    /// Check if asset is relevant for current platform
    fn is_relevant_asset(&self, name: &str) -> bool {
        let platform = std::env::consts::OS;
        let arch = std::env::consts::ARCH;

        // Match platform-specific assets
        match platform {
            "windows" => name.contains("windows") || name.contains(".msi") || name.contains(".exe"),
            "macos" => name.contains("macos") || name.contains("darwin") || name.contains(".dmg") || name.contains(".app"),
            "linux" => name.contains("linux") || name.contains(".AppImage") || name.contains(".tar.gz") || name.contains(".deb") || name.contains(".rpm"),
            _ => true, // Include all if unknown
        }
    }

    /// Get signature URL for an asset
    fn get_signature_url(&self, asset_url: &str) -> Option<String> {
        Some(format!("{}.sig", asset_url))
    }

    /// Check if cached release is stale
    fn is_cache_stale(&self, cached: &CachedReleaseInfo) -> bool {
        let max_age = Duration::hours(self.config.check_interval_hours as i64);
        Utc::now() - cached.checked_at > max_age
    }

    /// Check if release version is newer than current
    fn is_newer_version(&self, release: &ReleaseInfo) -> bool {
        version_compare(&release.version, &self.config.current_version).unwrap_or(false)
    }

    /// Load cached release info
    async fn load_from_cache(&self) -> Result<Option<CachedReleaseInfo>> {
        let cache_file = self.config.cache_dir.join(format!("release_{:?}.json", self.config.channel));

        if !cache_file.exists() {
            return Ok(None);
        }

        let content = tokio::fs::read_to_string(&cache_file).await
            .context("Failed to read cache file")?;

        let cached: CachedReleaseInfo = serde_json::from_str(&content)
            .context("Failed to parse cache file")?;

        Ok(Some(cached))
    }

    /// Save release info to cache
    async fn save_to_cache(&self, release: &ReleaseInfo) -> Result<()> {
        let cache_file = self.config.cache_dir.join(format!("release_{:?}.json", release.channel));

        let cached = CachedReleaseInfo {
            channel: release.channel,
            release: release.clone(),
            checked_at: Utc::now(),
        };

        let content = serde_json::to_string_pretty(&cached)
            .context("Failed to serialize cache")?;

        tokio::fs::write(&cache_file, content).await
            .context("Failed to write cache file")?;

        Ok(())
    }

    /// Get current config
    pub fn config(&self) -> &UpdateCheckerConfig {
        &self.config
    }

    /// Update config
    pub fn set_config(&mut self, config: UpdateCheckerConfig) {
        self.config = config;
    }
}

/// Simple version comparison (semver-aware)
fn version_compare(a: &str, b: &str) -> Option<bool> {
    // Simple semver comparison - in production, use semver crate
    let a_parts: Vec<&str> = a.split('.').collect();
    let b_parts: Vec<&str> = b.split('.').collect();

    for i in 0..3 {
        let a_val = a_parts.get(i).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        let b_val = b_parts.get(i).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);

        if a_val > b_val {
            return Some(true);
        } else if a_val < b_val {
            return Some(false);
        }
    }

    // Check for pre-release suffixes
    if a.contains('-') && !b.contains('-') {
        return Some(false); // Pre-release is older
    } else if !a.contains('-') && b.contains('-') {
        return Some(true);
    }

    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_compare() {
        assert_eq!(version_compare("1.0.0", "0.9.0"), Some(true));
        assert_eq!(version_compare("1.0.0", "1.0.0"), Some(false));
        assert_eq!(version_compare("1.0.1", "1.0.0"), Some(true));
        assert_eq!(version_compare("1.0.0-beta", "1.0.0"), Some(false));
        assert_eq!(version_compare("1.0.0", "1.0.0-beta"), Some(true));
    }
}