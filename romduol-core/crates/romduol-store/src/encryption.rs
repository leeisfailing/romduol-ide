//! Encryption support for SQLite databases using SQLCipher

use std::path::Path as StdPath;

use anyhow::Result;
use sqlx::sqlite::SqliteConnectOptions;
use tracing::{info, warn};

use romduol_types::{RomduolError, RomduolResult};

/// Configuration for database encryption
#[derive(Debug, Clone, Default)]
pub struct EncryptionConfig {
    /// Encryption password (empty = no encryption)
    pub password: String,
    /// Key derivation iterations (higher = more secure, slower)
    pub kdf_iter: u32,
    /// Page size for encrypted database
    pub page_size: u32,
    /// HMAC algorithm for page authentication
    pub hmac_algorithm: String,
    /// Cipher algorithm
    pub cipher: String,
}

impl EncryptionConfig {
    /// Create a new encryption config with password
    pub fn with_password(password: impl Into<String>) -> Self {
        Self {
            password: password.into(),
            kdf_iter: 256000, // Strong default (matches SQLCipher default)
            page_size: 4096,
            hmac_algorithm: "HMAC_SHA512".to_string(),
            cipher: "aes-256-cbc".to_string(),
        }
    }

    /// Check if encryption is enabled
    pub fn is_enabled(&self) -> bool {
        !self.password.is_empty()
    }
}

/// Manager for encrypted database operations
pub struct EncryptionManager;

impl EncryptionManager {
    /// Initialize encryption for a database connection
    /// This configures the connection options for SQLCipher
    pub fn initialize(config: &EncryptionConfig) -> RomduolResult<SqliteConnectOptions> {
        if !config.is_enabled() {
            return Err(RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::EncryptionFailed,
                    "Encryption config provided but password is empty",
                )
            ));
        }

        info!("Initializing SQLCipher encryption");

        #[cfg(feature = "encryption")]
        {
            // For SQLCipher, we need to set up the connection with encryption pragmas
            // These are applied after connection via PRAGMA statements
            let mut opts = SqliteConnectOptions::new()
                .filename(":memory:") // Placeholder, will be overridden
                .create_if_missing(true);

            // SQLCipher-specific pragmas will be applied in configure_encryption
            Ok(opts)
        }

        #[cfg(not(feature = "encryption"))]
        {
            warn!("Encryption feature not enabled, cannot use SQLCipher");
            Err(RomduolError::Store(
                romduol_types::StoreError::new(
                    romduol_types::StoreErrorKind::EncryptionFailed,
                    "Encryption feature not compiled. Enable 'encryption' feature in romduol-store.",
                )
            ))
        }
    }

    /// Apply encryption settings to an open database connection
    /// Must be called immediately after opening the connection
    #[cfg(feature = "encryption")]
    pub async fn configure_encryption(
        pool: &sqlx::Pool<sqlx::Sqlite>,
        config: &EncryptionConfig,
    ) -> RomduolResult<()> {
        if !config.is_enabled() {
            return Ok(());
        }

        info!("Applying SQLCipher encryption configuration");

        // Set encryption key - this must be the first PRAGMA after opening
        let key_pragma = format!("PRAGMA key = '{}'", config.password.replace("'", "''"));
        sqlx::query(&key_pragma)
            .execute(pool)
            .await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::EncryptionFailed,
                        format!("Failed to set encryption key: {}", e),
                    )
                )
            })?;

        // Verify the key works by trying to read the schema
        sqlx::query("SELECT sql FROM sqlite_master LIMIT 1")
            .execute(pool)
            .await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::EncryptionFailed,
                        format!("Encryption key verification failed: {}", e),
                    )
                )
            })?;

        // Apply additional SQLCipher settings
        let pragmas = [
            format!("PRAGMA kdf_iter = {}", config.kdf_iter),
            format!("PRAGMA page_size = {}", config.page_size),
            format!("PRAGMA cipher = '{}'", config.cipher),
            format!("PRAGMA hmac_algorithm = '{}'", config.hmac_algorithm),
            "PRAGMA cipher_page_size = 4096".to_string(),
            "PRAGMA cipher_kdf_algorithm = PBKDF2_HMAC_SHA512".to_string(),
        ];

        for pragma in pragmas {
            sqlx::query(&pragma)
                .execute(pool)
                .await
                .map_err(|e| {
                    RomduolError::Store(
                        romduol_types::StoreError::new(
                            romduol_types::StoreErrorKind::EncryptionFailed,
                            format!("Failed to apply PRAGMA '{}': {}", pragma, e),
                        )
                    )
                })?;
        }

        info!("SQLCipher encryption configured successfully");
        Ok(())
    }

    #[cfg(not(feature = "encryption"))]
    pub async fn configure_encryption(
        _pool: &sqlx::Pool<sqlx::Sqlite>,
        _config: &EncryptionConfig,
    ) -> RomduolResult<()> {
        Err(RomduolError::Store(
            romduol_types::StoreError::new(
                romduol_types::StoreErrorKind::EncryptionFailed,
                "Encryption feature not compiled",
            )
        ))
    }

    /// Change the encryption key of an existing database
    /// This requires the old key to be set first
    #[cfg(feature = "encryption")]
    pub async fn rekey(
        pool: &sqlx::Pool<sqlx::Sqlite>,
        old_password: &str,
        new_password: &str,
    ) -> RomduolResult<()> {
        info!("Changing encryption key (rekey)");

        // Set old key first
        let old_key_pragma = format!("PRAGMA key = '{}'", old_password.replace("'", "''"));
        sqlx::query(&old_key_pragma)
            .execute(pool)
            .await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::EncryptionFailed,
                        format!("Failed to set old encryption key: {}", e),
                    )
                )
            })?;

        // Rekey to new password
        let rekey_pragma = format!("PRAGMA rekey = '{}'", new_password.replace("'", "''"));
        sqlx::query(&rekey_pragma)
            .execute(pool)
            .await
            .map_err(|e| {
                RomduolError::Store(
                    romduol_types::StoreError::new(
                        romduol_types::StoreErrorKind::EncryptionFailed,
                        format!("Failed to rekey database: {}", e),
                    )
                )
            })?;

        info!("Database rekeyed successfully");
        Ok(())
    }

    /// Check if a database file is encrypted
    pub async fn is_encrypted(path: &StdPath) -> RomduolResult<bool> {
        if !path.exists() {
            return Ok(false);
        }

        // Try to open without key - if it fails with specific error, it's encrypted
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(false)
            .readonly(true);

        match sqlx::Pool::<sqlx::Sqlite>::connect_with(opts).await {
            Ok(pool) => {
                // Try to read - if it fails, it's encrypted
                match sqlx::query("SELECT 1").execute(&pool).await {
                    Ok(_) => Ok(false),
                    Err(_) => Ok(true),
                }
            }
            Err(_) => Ok(true), // Can't open at all, assume encrypted or corrupt
        }
    }
}