//! Database migration management

use std::path::Path;

use anyhow::Result;
use sqlx::{Pool, Sqlite, migrate::MigrateDatabase, Row};
use tracing::{info, warn, error};

use romduol_types::{RomduolError, RomduolResult};

/// Migration manager for handling database schema migrations
pub struct MigrationManager;

impl MigrationManager {
    /// Run all pending migrations
    pub async fn run_migrations(pool: &Pool<Sqlite>) -> RomduolResult<()> {
        info!("Running database migrations...");

        // Use sqlx's built-in migration runner
        sqlx::migrate!("./migrations")
            .run(pool)
            .await
            .map_err(|e| {
                error!("Migration failed: {}", e);
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::MigrationFailed,
                        format!("Migration failed: {}", e),
                    )
                )
            })?;

        info!("Migrations completed successfully");
        Ok(())
    }

    /// Check if database exists and create if needed
    pub async fn ensure_database_exists(database_url: &str) -> RomduolResult<()> {
        if !Sqlite::database_exists(database_url).await.unwrap_or(false) {
            info!("Database does not exist, creating: {}", database_url);
            Sqlite::create_database(database_url).await.map_err(|e| {
                error!("Failed to create database: {}", e);
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::ConnectionFailed,
                        format!("Failed to create database: {}", e),
                    )
                )
            })?;
            info!("Database created successfully");
        }
        Ok(())
    }

    /// Get the current migration version
    pub async fn get_current_version(pool: &Pool<Sqlite>) -> RomduolResult<Option<i64>> {
        // Check if _sqlx_migrations table exists
        let table_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='_sqlx_migrations')"
        )
        .fetch_one(pool)
        .await
        .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        if !table_exists {
            return Ok(None);
        }

        // Get the latest applied migration version
        let version: Option<i64> = sqlx::query_scalar(
            "SELECT MAX(version) FROM _sqlx_migrations"
        )
        .fetch_one(pool)
        .await
        .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        Ok(version)
    }

    /// List all applied migrations
    pub async fn list_applied_migrations(pool: &Pool<Sqlite>) -> RomduolResult<Vec<AppliedMigration>> {
        let rows = sqlx::query(
            "SELECT version, description, installed_on, success FROM _sqlx_migrations ORDER BY version"
        )
        .fetch_all(pool)
        .await
        .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let migrations = rows.into_iter().map(|row| AppliedMigration {
            version: row.get("version"),
            description: row.get("description"),
            installed_on: row.get("installed_on"),
            success: row.get("success"),
        }).collect();

        Ok(migrations)
    }

    /// Check if there are pending migrations
    pub async fn has_pending_migrations(pool: &Pool<Sqlite>) -> RomduolResult<bool> {
        // Get the highest available migration version from the migration source
        // This requires access to the migration files, which sqlx handles internally
        // For now, we'll check if the database is at the latest version by attempting to run migrations
        // in a dry-run mode (which isn't directly supported by sqlx)

        // Alternative: check if _sqlx_migrations table has the expected count
        // This is a best-effort check
        let applied_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 1"
        )
        .fetch_one(pool)
        .await
        .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        // We can't easily know the total available without filesystem access
        // Return false by default (assume up to date unless explicitly checked)
        Ok(applied_count == 0)
    }

    /// Validate database schema integrity
    pub async fn validate_schema(pool: &Pool<Sqlite>) -> RomduolResult<SchemaValidationResult> {
        info!("Validating database schema...");

        let mut result = SchemaValidationResult::default();

        // Check integrity
        let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        result.integrity_ok = integrity == "ok";
        if !result.integrity_ok {
            result.errors.push(format!("Integrity check failed: {}", integrity));
        }

        // Check foreign keys
        let fk_violations: i64 = sqlx::query_scalar("PRAGMA foreign_key_check")
            .fetch_one(pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        result.foreign_keys_ok = fk_violations == 0;
        if !result.foreign_keys_ok {
            result.errors.push(format!("Foreign key violations: {}", fk_violations));
        }

        // Check for required tables
        let required_tables = [
            "sessions",
            "messages",
            "branches",
            "memories",
            "providers",
            "models",
            "mcp_servers",
            "mcp_tools",
            "skills",
            "activity_log",
            "settings",
            "attached_files",
            "tool_calls",
        ];

        for table in required_tables {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?)"
            )
            .bind(table)
            .fetch_one(pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

            if !exists {
                result.missing_tables.push(table.to_string());
                result.errors.push(format!("Required table missing: {}", table));
            }
        }

        // Check indexes
        let expected_indexes = [
            ("idx_messages_session_id", "messages"),
            ("idx_messages_branch_id", "messages"),
            ("idx_branches_session_id", "branches"),
            ("idx_memories_session_id", "memories"),
            ("idx_activity_log_session_id", "activity_log"),
            ("idx_activity_log_timestamp", "activity_log"),
            ("idx_tool_calls_message_id", "tool_calls"),
            ("idx_attached_files_message_id", "attached_files"),
            ("idx_sessions_state", "sessions"),
            ("idx_sessions_updated_at", "sessions"),
        ];

        for (index_name, table_name) in expected_indexes {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name=?)"
            )
            .bind(index_name)
            .fetch_one(pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

            if !exists {
                result.missing_indexes.push(format!("{} on {}", index_name, table_name));
            }
        }

        result.valid = result.errors.is_empty();

        if result.valid {
            info!("Schema validation passed");
        } else {
            warn!("Schema validation failed: {:?}", result.errors);
        }

        Ok(result)
    }

    /// Reset database (drop all tables and re-run migrations)
    /// WARNING: This destroys all data!
    pub async fn reset_database(pool: &Pool<Sqlite>) -> RomduolResult<()> {
        warn!("Resetting database - ALL DATA WILL BE LOST!");

        // Get all table names
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx_%'"
        )
        .fetch_all(pool)
        .await
        .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        // Drop all tables
        for table in tables {
            sqlx::query(&format!("DROP TABLE IF EXISTS {}", table))
                .execute(pool)
                .await
                .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;
        }

        // Drop all indexes
        let indexes: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type='index' AND name NOT LIKE 'sqlite_%'"
        )
        .fetch_all(pool)
        .await
        .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        for index in indexes {
            sqlx::query(&format!("DROP INDEX IF EXISTS {}", index))
                .execute(pool)
                .await
                .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;
        }

        info!("All tables and indexes dropped, re-running migrations...");
        Self::run_migrations(pool).await
    }
}

/// Information about an applied migration
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AppliedMigration {
    pub version: i64,
    pub description: String,
    pub installed_on: chrono::DateTime<chrono::Utc>,
    pub success: bool,
}

/// Result of schema validation
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SchemaValidationResult {
    pub valid: bool,
    pub integrity_ok: bool,
    pub foreign_keys_ok: bool,
    pub missing_tables: Vec<String>,
    pub missing_indexes: Vec<String>,
    pub errors: Vec<String>,
}

impl SchemaValidationResult {
    pub fn is_valid(&self) -> bool {
        self.valid
    }
}