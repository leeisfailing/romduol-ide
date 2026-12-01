//! Database connection and pool management

use std::sync::Arc;
use std::time::Duration;

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, sqlite::SqlitePoolOptions, Row};
use tracing::{info, warn};

use crate::repositories::{
    SessionRepository, MessageRepository, BranchRepository, ToolCallRepository,
    AttachedFileRepository, MemoryRepository, ProviderRepository, ModelRepository,
    MCPServerRepository, MCPToolRepository, SkillRepository, ActivityLogRepository,
    SettingsRepository,
};
use super::DatabaseConfig;

/// Main database handle with connection pool and repository access
pub struct Database {
    pool: Arc<Pool<Sqlite>>,
    // Repository instances (lazy-initialized)
    session_repo: Option<SessionRepository>,
    message_repo: Option<MessageRepository>,
    branch_repo: Option<BranchRepository>,
    tool_call_repo: Option<ToolCallRepository>,
    attached_file_repo: Option<AttachedFileRepository>,
    memory_repo: Option<MemoryRepository>,
    provider_repo: Option<ProviderRepository>,
    model_repo: Option<ModelRepository>,
    mcp_server_repo: Option<MCPServerRepository>,
    mcp_tool_repo: Option<MCPToolRepository>,
    skill_repo: Option<SkillRepository>,
    activity_log_repo: Option<ActivityLogRepository>,
    settings_repo: Option<SettingsRepository>,
}

impl Database {
    /// Create a new database connection pool and run migrations
    pub async fn new(config: &DatabaseConfig) -> RomduolResult<Self> {
        info!("Initializing database at: {}", config.path);

        // Build connection string with options
        let mut conn_str = config.path.clone();

        // For file-based databases, enable WAL mode and other pragmas via connection options
        let pool = if config.path == ":memory:" {
            SqlitePoolOptions::new()
                .max_connections(config.max_connections)
                .acquire_timeout(Duration::from_secs(30))
                .idle_timeout(Duration::from_secs(config.idle_timeout_secs))
                .max_lifetime(Duration::from_secs(config.max_lifetime_secs))
                .connect(&conn_str)
                .await
        } else {
            SqlitePoolOptions::new()
                .max_connections(config.max_connections)
                .acquire_timeout(Duration::from_secs(30))
                .idle_timeout(Duration::from_secs(config.idle_timeout_secs))
                .max_lifetime(Duration::from_secs(config.max_lifetime_secs))
                .connect_with(
                    sqlx::sqlite::SqliteConnectOptions::new()
                        .filename(&config.path)
                        .create_if_missing(true)
                        .journal_mode(if config.wal_mode {
                            sqlx::sqlite::SqliteJournalMode::Wal
                        } else {
                            sqlx::sqlite::SqliteJournalMode::Delete
                        })
                        .synchronous(sqlx::sqlite::SqliteSynchronous::Normal)
                        .busy_timeout(Duration::from_millis(5000))
                        .pragma("foreign_keys", "ON")
                        .pragma("temp_store", "MEMORY")
                        .pragma("mmap_size", "67108864") // 64MB (reduced from 256MB for memory efficiency)
                        .pragma("page_size", "4096")
                )
                .await
        }.map_err(|e| {
            RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::ConnectionFailed,
                    format!("Failed to connect to database: {}", e),
                )
            )
        })?;

        info!("Database connection pool created with {} max connections, idle_timeout={}s, max_lifetime={}s",
            config.max_connections, config.idle_timeout_secs, config.max_lifetime_secs);

        // Run migrations
        Self::run_migrations(&pool).await?;

        // Apply PRAGMA settings after connection
        if config.wal_mode && config.path != ":memory:" {
            Self::configure_wal_mode(&pool).await?;
        }

        Ok(Self {
            pool: Arc::new(pool),
            session_repo: None,
            message_repo: None,
            branch_repo: None,
            tool_call_repo: None,
            attached_file_repo: None,
            memory_repo: None,
            provider_repo: None,
            model_repo: None,
            mcp_server_repo: None,
            mcp_tool_repo: None,
            skill_repo: None,
            activity_log_repo: None,
            settings_repo: None,
        })
    }

    /// Get a reference to the underlying pool
    pub fn pool(&self) -> &Pool<Sqlite> {
        &self.pool
    }

    /// Get a clone of the Arc<Pool> for use in other tasks (cheap Arc clone)
    pub fn pool_clone(&self) -> Arc<Pool<Sqlite>> {
        self.pool.clone()
    }

    /// Run database migrations
    async fn run_migrations(pool: &Pool<Sqlite>) -> RomduolResult<()> {
        info!("Running database migrations...");

        sqlx::migrate!("./migrations")
            .run(pool)
            .await
            .map_err(|e| {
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

    /// Configure WAL mode and other performance settings
    async fn configure_wal_mode(pool: &Pool<Sqlite>) -> RomduolResult<()> {
        // Verify WAL mode is active
        let row = sqlx::query("PRAGMA journal_mode")
            .fetch_one(pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let journal_mode: String = row.get(0);
        info!("Journal mode: {}", journal_mode);

        if journal_mode != "wal" {
            warn!("WAL mode not active, current mode: {}", journal_mode);
        }

        // Additional performance settings - optimized for memory efficiency
        let pragmas = [
            "PRAGMA synchronous = NORMAL",
            "PRAGMA temp_store = MEMORY",
            "PRAGMA mmap_size = 67108864",     // 64MB mmap (virtual memory, not physical)
            "PRAGMA page_size = 4096",
            "PRAGMA cache_size = -16384",     // 16MB cache (reduced from 32MB for memory efficiency)
            "PRAGMA journal_size_limit = 67108864", // 64MB WAL file limit
            "PRAGMA wal_autocheckpoint = 1000", // Checkpoint every 1000 pages
        ];

        for pragma in pragmas {
            sqlx::query(pragma)
                .execute(pool)
                .await
                .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;
        }

        Ok(())
    }

    /// Get the session repository
    pub fn session_repository(&mut self) -> &SessionRepository {
        if self.session_repo.is_none() {
            self.session_repo = Some(SessionRepository::new(self.pool_clone()));
        }
        self.session_repo.as_ref().unwrap()
    }

    /// Get the message repository
    pub fn message_repository(&mut self) -> &MessageRepository {
        if self.message_repo.is_none() {
            self.message_repo = Some(MessageRepository::new(self.pool_clone()));
        }
        self.message_repo.as_ref().unwrap()
    }

    /// Get the branch repository
    pub fn branch_repository(&mut self) -> &BranchRepository {
        if self.branch_repo.is_none() {
            self.branch_repo = Some(BranchRepository::new(self.pool_clone()));
        }
        self.branch_repo.as_ref().unwrap()
    }

    /// Get the tool call repository
    pub fn tool_call_repository(&mut self) -> &ToolCallRepository {
        if self.tool_call_repo.is_none() {
            self.tool_call_repo = Some(ToolCallRepository::new(self.pool_clone()));
        }
        self.tool_call_repo.as_ref().unwrap()
    }

    /// Get the attached file repository
    pub fn attached_file_repository(&mut self) -> &AttachedFileRepository {
        if self.attached_file_repo.is_none() {
            self.attached_file_repo = Some(AttachedFileRepository::new(self.pool_clone()));
        }
        self.attached_file_repo.as_ref().unwrap()
    }

    /// Get the memory repository
    pub fn memory_repository(&mut self) -> &MemoryRepository {
        if self.memory_repo.is_none() {
            self.memory_repo = Some(MemoryRepository::new(self.pool_clone()));
        }
        self.memory_repo.as_ref().unwrap()
    }

    /// Get the provider repository
    pub fn provider_repository(&mut self) -> &ProviderRepository {
        if self.provider_repo.is_none() {
            self.provider_repo = Some(ProviderRepository::new(self.pool_clone()));
        }
        self.provider_repo.as_ref().unwrap()
    }

    /// Get the model repository
    pub fn model_repository(&mut self) -> &ModelRepository {
        if self.model_repo.is_none() {
            self.model_repo = Some(ModelRepository::new(self.pool_clone()));
        }
        self.model_repo.as_ref().unwrap()
    }

    /// Get the MCP server repository
    pub fn mcp_server_repository(&mut self) -> &MCPServerRepository {
        if self.mcp_server_repo.is_none() {
            self.mcp_server_repo = Some(MCPServerRepository::new(self.pool_clone()));
        }
        self.mcp_server_repo.as_ref().unwrap()
    }

    /// Get the MCP tool repository
    pub fn mcp_tool_repository(&mut self) -> &MCPToolRepository {
        if self.mcp_tool_repo.is_none() {
            self.mcp_tool_repo = Some(MCPToolRepository::new(self.pool_clone()));
        }
        self.mcp_tool_repo.as_ref().unwrap()
    }

    /// Get the skill repository
    pub fn skill_repository(&mut self) -> &SkillRepository {
        if self.skill_repo.is_none() {
            self.skill_repo = Some(SkillRepository::new(self.pool_clone()));
        }
        self.skill_repo.as_ref().unwrap()
    }

    /// Get the activity log repository
    pub fn activity_log_repository(&mut self) -> &ActivityLogRepository {
        if self.activity_log_repo.is_none() {
            self.activity_log_repo = Some(ActivityLogRepository::new(self.pool_clone()));
        }
        self.activity_log_repo.as_ref().unwrap()
    }

    /// Get the settings repository
    pub fn settings_repository(&mut self) -> &SettingsRepository {
        if self.settings_repo.is_none() {
            self.settings_repo = Some(SettingsRepository::new(self.pool_clone()));
        }
        self.settings_repo.as_ref().unwrap()
    }

    /// Execute a transaction
    pub async fn transaction<F, R, E>(&self, f: F) -> Result<R, E>
    where
        F: for<'c> FnOnce(&'c mut sqlx::Transaction<'c, Sqlite>) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<R, E>> + Send + 'c>>,
        E: From<sqlx::Error>,
    {
        let mut tx = self.pool().begin().await?;
        let result = f(&mut tx).await?;
        tx.commit().await?;
        Ok(result)
    }

    /// Health check - verify database is accessible
    pub async fn health_check(&self) -> RomduolResult<()> {
        sqlx::query("SELECT 1")
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;
        Ok(())
    }

    /// Get database statistics
    pub async fn get_stats(&self) -> RomduolResult<DatabaseStats> {
        let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE deleted_at IS NULL")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let messages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let branches: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM branches")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let memories: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let providers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM providers WHERE enabled = 1")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let mcp_servers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mcp_servers WHERE enabled = 1")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let skills: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM skills WHERE enabled = 1")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        // Get database file size
        let page_count: i64 = sqlx::query_scalar("PRAGMA page_count")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let page_size: i64 = sqlx::query_scalar("PRAGMA page_size")
            .fetch_one(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(romduol_types::StoreError::from(e)))?;

        let file_size_bytes = page_count * page_size;

        Ok(DatabaseStats {
            sessions,
            messages,
            branches,
            memories,
            providers,
            mcp_servers,
            skills,
            file_size_bytes,
        })
    }
}

/// Database statistics
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DatabaseStats {
    pub sessions: i64,
    pub messages: i64,
    pub branches: i64,
    pub memories: i64,
    pub providers: i64,
    pub mcp_servers: i64,
    pub skills: i64,
    pub file_size_bytes: i64,
}

impl std::fmt::Display for DatabaseStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Sessions: {}, Messages: {}, Branches: {}, Memories: {}, Providers: {}, MCP Servers: {}, Skills: {}, Size: {:.2} MB",
            self.sessions,
            self.messages,
            self.branches,
            self.memories,
            self.providers,
            self.mcp_servers,
            self.skills,
            self.file_size_bytes as f64 / (1024.0 * 1024.0)
        )
    }
}