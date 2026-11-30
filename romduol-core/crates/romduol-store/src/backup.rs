//! Backup management for SQLite databases

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Pool, Sqlite};
use tempfile::tempdir;
use tokio::fs;
use tracing::{info, warn, error};

use romduol_types::{RomduolError, RomduolResult};

/// Configuration for backup operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupConfig {
    /// Directory where backups are stored
    pub backup_dir: PathBuf,
    /// Maximum number of backups to keep (oldest deleted first)
    pub max_backups: usize,
    /// Whether to compress backups (using gzip)
    pub compress: bool,
    /// Whether to verify backup integrity after creation
    pub verify: bool,
    /// Backup interval in seconds (for automatic backups)
    pub interval_secs: u64,
}

impl Default for BackupConfig {
    fn default() -> Self {
        Self {
            backup_dir: dirs::data_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("romduol")
                .join("backups"),
            max_backups: 10,
            compress: true,
            verify: true,
            interval_secs: 3600, // 1 hour
        }
    }
}

/// Information about a backup file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    /// Backup file path
    pub path: PathBuf,
    /// Original database path
    pub source_path: PathBuf,
    /// Backup creation timestamp
    pub created_at: DateTime<Utc>,
    /// Backup file size in bytes
    pub size_bytes: u64,
    /// Whether the backup is compressed
    pub compressed: bool,
    /// Database page count at backup time
    pub page_count: i64,
    /// Database page size at backup time
    pub page_size: i64,
    /// SHA256 checksum of the backup file
    pub checksum: String,
}

/// Manager for database backup operations
pub struct BackupManager {
    pool: Pool<Sqlite>,
    config: BackupConfig,
}

impl BackupManager {
    /// Create a new backup manager with the given pool and configuration
    pub fn new(pool: Pool<Sqlite>, config: BackupConfig) -> Self {
        Self { pool, config }
    }

    /// Create a backup of the database
    pub async fn create_backup(
        &self,
        source_path: &Path,
    ) -> RomduolResult<BackupInfo> {
        info!("Creating database backup for: {:?}", source_path);

        // Ensure backup directory exists
        fs::create_dir_all(&self.config.backup_dir).await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to create backup directory: {}", e),
                )
            )
        })?;

        // Get database info before backup
        let page_count: i64 = sqlx::query_scalar("PRAGMA page_count")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let page_size: i64 = sqlx::query_scalar("PRAGMA page_size")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        // Create backup using SQLite's backup API
        let timestamp = Utc::now();
        let filename = format!(
            "romduol-backup-{}.db{}",
            timestamp.format("%Y%m%d-%H%M%S"),
            if self.config.compress { ".gz" } else { "" }
        );
        let backup_path = self.config.backup_dir.join(&filename);

        // Create a temporary directory for the backup process
        let temp_dir = tempdir().map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to create temp directory: {}", e),
                )
            )
        })?;

        let temp_backup_path = temp_dir.path().join("backup.db");

        // Use SQLite's online backup API
        // We need to get the underlying connection to use the backup API
        let mut conn = pool.acquire().await.map_err(|e| {
            RomduolError::Store(romduol_types::StoreError::new(
                romduol_types::StoreErrorKind::BackupFailed,
                format!("Failed to acquire connection: {}", e),
            ))
        })?;

        // Perform the backup using VACUUM INTO (SQLite 3.27+)
        // This creates a consistent snapshot
        let vacuum_sql = format!("VACUUM INTO '{}'", temp_backup_path.display());
        sqlx::query(&vacuum_sql)
            .execute(&mut *conn)
            .await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("VACUUM INTO failed: {}", e),
                    )
                )
            })?;

        // Verify the backup if configured
        if self.config.verify {
            self.verify_backup(&temp_backup_path).await?;
        }

        // Read the backup file
        let backup_data = fs::read(&temp_backup_path).await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to read backup file: {}", e),
                )
            )
        })?;

        // Calculate checksum
        let checksum = self.calculate_checksum(&backup_data);

        // Compress if configured
        let final_data = if self.config.compress {
            self.compress_data(&backup_data).await?
        } else {
            backup_data
        };

        // Write final backup
        fs::write(&backup_path, &final_data).await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to write backup file: {}", e),
                )
            )
        })?;

        let size_bytes = final_data.len() as u64;

        let backup_info = BackupInfo {
            path: backup_path.clone(),
            source_path: source_path.to_path_buf(),
            created_at: timestamp,
            size_bytes,
            compressed: self.config.compress,
            page_count,
            page_size,
            checksum,
        };

        info!("Backup created successfully: {:?} ({} bytes)", backup_path, size_bytes);

        // Clean up old backups
        self.cleanup_old_backups().await?;

        Ok(backup_info)
    }

    /// Verify a backup file by attempting to open it
    async fn verify_backup(&self, backup_path: &Path) -> RomduolResult<()> {
        info!("Verifying backup: {:?}", backup_path);

        // Try to open the backup as a read-only database
        let opts = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(backup_path)
            .create_if_missing(false)
            .readonly(true);

        let pool = Pool::<Sqlite>::connect_with(opts).await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to open backup for verification: {}", e),
                )
            )
        })?;

        // Try a simple query
        sqlx::query("SELECT 1")
            .execute(&pool)
            .await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("Backup verification query failed: {}", e),
                    )
                )
            })?;

        // Check integrity
        let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&pool)
            .await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("Integrity check failed: {}", e),
                    )
                )
            })?;

        if integrity != "ok" {
            return Err(RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Backup integrity check failed: {}", integrity),
                )
            ));
        }

        info!("Backup verification passed");
        Ok(())
    }

    /// Calculate SHA256 checksum of data
    fn calculate_checksum(&self, data: &[u8]) -> String {
        use sha2::{Sha256, Digest};
        let mut hasher = Sha256::new();
        hasher.update(data);
        format!("{:x}", hasher.finalize())
    }

    /// Compress data using gzip
    async fn compress_data(&self, data: &[u8]) -> RomduolResult<Vec<u8>> {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Compression failed: {}", e),
                )
            )
        })?;
        encoder.finish().map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Compression finish failed: {}", e),
                )
            )
        })
    }

    /// Decompress data using gzip
    async fn decompress_data(&self, data: &[u8]) -> RomduolResult<Vec<u8>> {
        use flate2::read::GzDecoder;
        use std::io::Read;

        let mut decoder = GzDecoder::new(data);
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed).map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Decompression failed: {}", e),
                )
            )
        })?;
        Ok(decompressed)
    }

    /// Clean up old backups beyond the max_backups limit
    async fn cleanup_old_backups(&self) -> RomduolResult<()> {
        let mut entries: Vec<_> = fs::read_dir(&self.config.backup_dir).await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("Failed to read backup directory: {}", e),
                    )
                )
            })?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name().to_string_lossy().starts_with("romduol-backup-")
            })
            .collect();

        // Sort by modification time (oldest first)
        entries.sort_by_key(|e| e.metadata().map(|m| m.modified().unwrap_or(SystemTime::UNIX_EPOCH)).unwrap_or(SystemTime::UNIX_EPOCH));

        // Remove excess backups
        while entries.len() > self.config.max_backups {
            let oldest = entries.remove(0);
            fs::remove_file(oldest.path()).await.map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("Failed to remove old backup: {}", e),
                    )
                )
            })?;
            warn!("Removed old backup: {:?}", oldest.path());
        }

        Ok(())
    }

    /// List all available backups
    pub async fn list_backups(&self) -> RomduolResult<Vec<BackupInfo>> {
        let mut backups = Vec::new();

        let mut entries = fs::read_dir(&self.config.backup_dir).await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to read backup directory: {}", e),
                )
            )
        })?;

        while let Some(entry) = entries.next_entry().await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to read backup entry: {}", e),
                )
            )
        })? {
            let filename = entry.file_name().to_string_lossy().to_string();
            if !filename.starts_with("romduol-backup-") {
                continue;
            }

            let metadata = entry.metadata().await.map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("Failed to get backup metadata: {}", e),
                    )
                )
            })?;

            let created_at: DateTime<Utc> = metadata.modified().map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("Failed to get modification time: {}", e),
                    )
                )
            })?.into();

            let size_bytes = metadata.len();

            // Try to read checksum from a sidecar file or calculate it
            let checksum = if entry.path().with_extension("sha256").exists() {
                fs::read_to_string(entry.path().with_extension("sha256")).await.unwrap_or_default()
            } else {
                // Calculate on demand
                let data = fs::read(entry.path()).await.unwrap_or_default();
                self.calculate_checksum(&data)
            };

            backups.push(BackupInfo {
                path: entry.path(),
                source_path: PathBuf::new(), // Would need to store this in metadata
                created_at,
                size_bytes,
                compressed: filename.ends_with(".gz"),
                page_count: 0, // Would need to store in metadata
                page_size: 0,
                checksum,
            });
        }

        // Sort by creation time (newest first)
        backups.sort_by(|a, b| b.created_at.cmp(&a.created_at));

        Ok(backups)
    }

    /// Restore a database from a backup
    pub async fn restore_backup(
        &self,
        backup_info: &BackupInfo,
        target_path: &Path,
    ) -> RomduolResult<()> {
        info!("Restoring backup from: {:?} to: {:?}", backup_info.path, target_path);

        // Read backup file
        let backup_data = fs::read(&backup_info.path).await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to read backup file: {}", e),
                )
            )
        })?;

        // Verify checksum
        let calculated_checksum = self.calculate_checksum(&backup_data);
        if calculated_checksum != backup_info.checksum {
            return Err(RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    "Backup checksum mismatch - file may be corrupted",
                )
            ));
        }

        // Decompress if needed
        let db_data = if backup_info.compressed {
            self.decompress_data(&backup_data).await?
        } else {
            backup_data
        };

        // Write to target path
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).await.map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("Failed to create target directory: {}", e),
                    )
                )
            })?;
        }

        fs::write(target_path, &db_data).await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to write restored database: {}", e),
                )
            )
        })?;

        // Verify restored database
        let opts = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(target_path)
            .create_if_missing(false)
            .readonly(true);

        let pool = Pool::<Sqlite>::connect_with(opts).await.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    format!("Failed to open restored database: {}", e),
                )
            )
        })?;

        sqlx::query("PRAGMA integrity_check")
            .execute(&pool)
            .await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::BackupFailed,
                        format!("Restored database integrity check failed: {}", e),
                    )
                )
            })?;

        info!("Database restored successfully from backup");
        Ok(())
    }

    /// Get the backup configuration
    pub fn config(&self) -> &BackupConfig {
        &self.config
    }
}