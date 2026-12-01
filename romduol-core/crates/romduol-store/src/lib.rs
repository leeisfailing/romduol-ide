//! romduol-store - SQLite persistence layer for Romduol IDE
//!
//! Provides a complete SQLite-based storage solution with:
//! - Repository pattern for all entities
//! - SQLx async operations
//! - FTS5 full-text search on messages
//! - WAL mode for better concurrency
//! - SQLCipher encryption at rest
//! - Backup/restore utilities
//! - Migration management

pub mod database;
pub mod repositories;
pub mod encryption;
pub mod backup;
pub mod migrations;

use std::path::Path;

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite};

pub use database::Database;
pub use encryption::{EncryptionConfig, EncryptionManager};
pub use backup::{BackupManager, BackupConfig, BackupInfo};
pub use migrations::{MigrationManager, AppliedMigration, SchemaValidationResult};

// Re-export commonly used types
pub use romduol_types::store::{
    SessionRow, MessageRow, BranchRow, ToolCallRow, AttachedFileRow,
    MemoryEntry, ProviderRow, ModelRow, MCPServerRow, MCPTraitRow,
    SkillRow, ActivityLogRow, AppSettingsRow,
};

/// Configuration for the database connection
#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    /// Path to the SQLite database file
    pub path: String,
    /// Maximum number of connections in the pool (reduced from 10 to 5 for memory efficiency - SQLite doesn't benefit from many connections)
    pub max_connections: u32,
    /// Connection pool idle timeout in seconds (shrink-to-fit behavior)
    pub idle_timeout_secs: u64,
    /// Maximum connection lifetime in seconds
    pub max_lifetime_secs: u64,
    /// Enable WAL mode for better concurrency
    pub wal_mode: bool,
    /// Encryption configuration (optional)
    pub encryption: Option<EncryptionConfig>,
    /// Backup configuration
    pub backup: Option<BackupConfig>,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: "romduol.db".to_string(),
            max_connections: 5,
            idle_timeout_secs: 300, // 5 minutes
            max_lifetime_secs: 1800, // 30 minutes
            wal_mode: true,
            encryption: None,
            backup: None,
        }
    }
}

/// Main entry point for the store
pub struct Store {
    database: Database,
    backup_manager: Option<BackupManager>,
}

impl Store {
    /// Create a new store with the given configuration
    pub async fn new(config: DatabaseConfig) -> RomduolResult<Self> {
        // Setup encryption if configured
        if let Some(ref enc_config) = config.encryption {
            EncryptionManager::initialize(enc_config)?;
        }

        // Create database connection
        let database = Database::new(&config).await?;
        let pool = database.pool().clone();

        // Initialize backup manager if configured
        let backup_manager = config.backup.map(|bc| BackupManager::new(pool, bc));

        Ok(Self {
            database,
            backup_manager,
        })
    }

    /// Get a reference to the database
    pub fn database(&self) -> &Database {
        &self.database
    }

    /// Get a mutable reference to the database
    pub fn database_mut(&mut self) -> &mut Database {
        &mut self.database
    }

    /// Get the backup manager if available
    pub fn backup_manager(&self) -> Option<&BackupManager> {
        self.backup_manager.as_ref()
    }

    /// Create a backup of the database
    pub async fn backup(&self, destination: &Path) -> RomduolResult<()> {
        if let Some(ref bm) = self.backup_manager {
            bm.create_backup(destination).await
        } else {
            Err(RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    "Backup not configured".to_string(),
                )
            ))
        }
    }

    /// Restore database from a backup
    pub async fn restore(&self, backup_info: &romduol_store::BackupInfo, target_path: &Path) -> RomduolResult<()> {
        if let Some(ref bm) = self.backup_manager {
            bm.restore_backup(backup_info, target_path).await
        } else {
            Err(RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::BackupFailed,
                    "Backup not configured".to_string(),
                )
            ))
        }
    }

    /// Run a full-text search on messages
    pub async fn search_messages(&self, session_id: &str, query: &str) -> RomduolResult<Vec<MessageRow>> {
        self.database.message_repository().search(session_id, query).await
    }

    /// Run a full-text search across all messages
    pub async fn search_all_messages(&self, query: &str) -> RomduolResult<Vec<MessageRow>> {
        self.database.message_repository().search_all(query).await
    }
}

/// Initialize a new store with default configuration
pub async fn initialize_store(path: &str) -> RomduolResult<Store> {
    let config = DatabaseConfig {
        path: path.to_string(),
        ..Default::default()
    };
    Store::new(config).await
}

/// Initialize a new encrypted store
pub async fn initialize_encrypted_store(path: &str, password: &str) -> RomduolResult<Store> {
    let config = DatabaseConfig {
        path: path.to_string(),
        encryption: Some(EncryptionConfig {
            password: password.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    };
    Store::new(config).await
}

/// Convenience function to create an in-memory store for testing
#[cfg(test)]
pub async fn create_test_store() -> RomduolResult<Store> {
    let config = DatabaseConfig {
        path: ":memory:".to_string(),
        max_connections: 1,
        idle_timeout_secs: 60,
        max_lifetime_secs: 300,
        wal_mode: false,
        encryption: None,
        backup: None,
    };
    Store::new(config).await
}