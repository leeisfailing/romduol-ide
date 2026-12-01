//! Encryption support for SQLite databases using SQLCipher and application-level data encryption
//!
//! This module provides two levels of encryption:
//! 1. SQLCipher encryption for the entire database (feature-gated)
//! 2. AES-GCM application-level encryption for sensitive data like API keys

use std::path::Path as StdPath;

use anyhow::Result;
use sqlx::sqlite::SqliteConnectOptions;
use tracing::{info, warn};

#[cfg(feature = "encryption")]
use zeroize::Zeroize;

use romduol_types::{RomduolError, RomduolResult};

#[cfg(feature = "encryption")]
use hex;

/// Convert a password to a hex-encoded blob for safe use in SQLCipher PRAGMA statements.
/// This avoids all SQL injection risks by using only hex characters (0-9, a-f).
#[cfg(feature = "encryption")]
pub fn password_to_hex_blob(password: &str) -> String {
    // Use SQLCipher's key derivation: we pass the passphrase as a hex-encoded blob
    // The format is: "x'hexdata'" which is a blob literal in SQLite
    // Hex encoding ensures no SQL metacharacters can appear
    hex::encode(password.as_bytes())
}

#[cfg(not(feature = "encryption"))]
pub fn password_to_hex_blob(password: &str) -> String {
    // Fallback without hex feature - use password directly (NOT secure, feature-gated)
    // This is a fallback for systems without the hex crate
    // In production, always compile with the encryption feature
    warn!("Using fallback password encoding without hex feature");
    hex_encode_fallback(password.as_bytes())
}

/// Simple hex encoding fallback when hex crate is not available
fn hex_encode_fallback(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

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

        // Set encryption key using hex-encoded blob literal to prevent SQL injection
        // Format: PRAGMA key = x'hexdata' - blob literal with only hex chars (0-9, a-f)
        let key_hex = password_to_hex_blob(&config.password);
        let key_pragma = format!("PRAGMA key = x'{}'", key_hex);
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

        // Set old key first using hex-encoded blob literal to prevent SQL injection
        let old_key_hex = password_to_hex_blob(old_password);
        let old_key_pragma = format!("PRAGMA key = x'{}'", old_key_hex);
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

        // Rekey to new password using hex-encoded blob literal
        let new_key_hex = password_to_hex_blob(new_password);
        let rekey_pragma = format!("PRAGMA rekey = x'{}'", new_key_hex);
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
            .create_if_missing(false);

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

// ============================================================================
// Application-Level Data Encryption (AES-GCM)
// ============================================================================

/// Error type for data encryption operations
#[derive(Debug, thiserror::Error)]
pub enum DataEncryptionError {
    #[error("Encryption key not initialized")]
    KeyNotInitialized,
    #[error("Invalid encrypted data format")]
    InvalidFormat,
    #[error("Decryption failed: {0}")]
    DecryptionFailed(String),
    #[error("Encryption failed: {0}")]
    EncryptionFailed(String),
    #[error("Key derivation failed: {0}")]
    KeyDerivationFailed(String),
}

impl From<DataEncryptionError> for RomduolError {
    fn from(err: DataEncryptionError) -> Self {
        RomduolError::Store(romduol_types::StoreError::new(
            romduol_types::StoreErrorKind::EncryptionFailed,
            err.to_string(),
        ))
    }
}

/// Master key for application-level encryption
/// Stored securely in memory and zeroized on drop
#[cfg(feature = "encryption")]
pub struct DataKeyManager {
    key: Option<[u8; 32]>, // AES-256 key
}

#[cfg(feature = "encryption")]
impl DataKeyManager {
    /// Create a new key manager with no key
    pub fn new() -> Self {
        Self { key: None }
    }

    /// Initialize the key manager with a master key
    /// The key is derived from user input using HKDF
    pub fn initialize(&mut self, master_password: &str, salt: &[u8]) -> Result<(), DataEncryptionError> {
        use aes_gcm::aead::{Aead, KeyInit};
        use aes_gcm::Aes256Gcm;
        use hkdf::Hkdf;
        use sha2::{Digest, Sha256};

        // Derive a key using HKDF
        let hkdf: Hkdf<Sha256> = Hkdf::new(None, salt);
        let mut key = [0u8; 32];
        hkdf.expand(master_password.as_bytes(), &mut key)
            .map_err(|e| DataEncryptionError::KeyDerivationFailed(e.to_string()))?;

        self.key = Some(key);
        Ok(())
    }

    /// Initialize from an existing key (for testing/emergency)
    pub fn initialize_from_key(&mut self, key: [u8; 32]) {
        self.key = Some(key);
    }

    /// Get the current key
    pub fn key(&self) -> Option<&[u8; 32]> {
        self.key.as_ref()
    }

    /// Check if key is initialized
    pub fn is_initialized(&self) -> bool {
        self.key.is_some()
    }

    /// Secure a value to derive a fixed-length key
    pub fn derive_key(input: &[u8], context: &[u8]) -> [u8; 32] {
        use hkdf::Hkdf;
        use sha2::{Digest, Sha256};

        let hkdf: Hkdf<Sha256> = Hkdf::new(None, input);
        let mut key = [0u8; 32];
        hkdf.expand(context, &mut key).expect("HKDF should succeed with valid input");
        key
    }

    /// Clear the key from memory
    pub fn clear(&mut self) {
        if let Some(ref mut key) = self.key {
            key.fill(0);
            key.zeroize();
        }
        self.key = None;
    }
}

#[cfg(feature = "encryption")]
impl Drop for DataKeyManager {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(feature = "encryption")]
impl Default for DataKeyManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Master key for application-level encryption (disabled without encryption feature)
#[cfg(not(feature = "encryption"))]
pub struct DataKeyManager {
    _private: (),
}

#[cfg(not(feature = "encryption"))]
impl DataKeyManager {
    /// Create a new key manager with no key
    pub fn new() -> Self {
        Self { _private: () }
    }

    /// Initialize from an existing key (for testing/emergency)
    pub fn initialize_from_key(&mut self, _key: [u8; 32]) {
        // No-op without encryption
    }

    /// Get the current key
    pub fn key(&self) -> Option<&[u8; 32]> {
        None
    }

    /// Check if key is initialized
    pub fn is_initialized(&self) -> bool {
        false
    }
}

#[cfg(not(feature = "encryption"))]
impl Default for DataKeyManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Encrypt data using AES-GCM
#[cfg(feature = "encryption")]
pub fn encrypt_data(key: &[u8; 32], plaintext: &str) -> Result<String, DataEncryptionError> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce, NonceRequirements};
    use rand::RngCore;

    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| DataEncryptionError::EncryptionFailed(e.to_string()))?;

    // Generate a random nonce (12 bytes for GCM is recommended)
    let nonce_bytes = <aes_gcm::aead::OsRng as rand::RngCore>::next_u128() as u64;
    let mut nonce_arr = [0u8; 12];
    nonce_arr[..8].copy_from_slice(&nonce_bytes.to_be_bytes());
    // Fill remaining bytes with random
    for b in nonce_arr[8..].iter_mut() {
        *b = rand::thread_rng().next_u32() as u8;
    }

    let nonce = Nonce::from_slice(&nonce_arr);

    // Use associated data for context (version + context)
    let aad = b"romduol:provider_key:v1";

    let ciphertext = cipher.encrypt(nonce, aes_gcm::aead::Payload {
        msg: plaintext.as_bytes(),
        aad,
    }).map_err(|e| DataEncryptionError::EncryptionFailed(e.to_string()))?;

    // Format: base64(nonce) + ":" + base64(ciphertext)
    let nonce_b64 = base64_encode(&nonce_arr);
    let ct_b64 = base64_encode(&ciphertext);

    Ok(format!("{}:{}", nonce_b64, ct_b64))
}

/// Decrypt data using AES-GCM
#[cfg(feature = "encryption")]
pub fn decrypt_data(key: &[u8; 32], encrypted: &str) -> Result<String, DataEncryptionError> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce};

    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| DataEncryptionError::DecryptionFailed(e.to_string()))?;

    // Parse the encrypted string
    let parts: Vec<&str> = encrypted.splitn(2, ':').collect();
    if parts.len() != 2 {
        return Err(DataEncryptionError::InvalidFormat);
    }

    let nonce_bytes = base64_decode(parts[0]).map_err(|e| DataEncryptionError::InvalidFormat)?;
    if nonce_bytes.len() != 12 {
        return Err(DataEncryptionError::InvalidFormat);
    }

    let ciphertext = base64_decode(parts[1]).map_err(|e| DataEncryptionError::DecryptionFailed(e.to_string()))?;

    let nonce = Nonce::from_slice(&nonce_bytes);
    let aad = b"romduol:provider_key:v1";

    let plaintext = cipher.decrypt(nonce, aes_gcm::aead::Payload {
        msg: &ciphertext,
        aad,
    }).map_err(|e| DataEncryptionError::DecryptionFailed(e.to_string()))?;

    String::from_utf8(plaintext).map_err(|e| DataEncryptionError::DecryptionFailed(e.to_string()))
}

/// Simple base64 encode (no external dependency)
#[cfg(feature = "encryption")]
fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(data.len() * 4 / 3 + 4);

    let mut i = 0;
    while i < data.len() {
        let b1 = data[i] as usize;
        result.push(TABLE[b1 >> 2] as char);

        if i + 1 < data.len() {
            let b2 = data[i + 1] as usize;
            result.push(TABLE[(b1 & 0x03) << 4 | (b2 >> 4)] as char);

            if i + 2 < data.len() {
                let b3 = data[i + 2] as usize;
                result.push(TABLE[(b2 & 0x0f) << 2 | (b3 >> 6)] as char);
                result.push(TABLE[b3 & 0x3f] as char);
                i += 3;
            } else {
                result.push(TABLE[(b2 & 0x0f) << 2] as char);
                result.push('=');
                i += 2;
            }
        } else {
            result.push(TABLE[(b1 & 0x03) << 4] as char);
            result.push('=');
            result.push('=');
            i += 1;
        }
    }

    result
}

/// Simple base64 decode (no external dependency)
#[cfg(feature = "encryption")]
fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = Vec::new();

    // Build reverse lookup table
    let mut decode_table = [0u8; 256];
    for (i, &b) in TABLE.iter().enumerate() {
        decode_table[b as usize] = i as u8;
    }

    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c1 = chars[i] as usize;
        if c1 >= 256 || input.as_bytes()[i] == b'=' {
            i += 1;
            continue;
        }

        let v1 = decode_table[c1];

        if i + 1 < chars.len() {
            let c2 = chars[i + 1] as usize;
            if c2 >= 256 || input.as_bytes()[i + 1] == b'=' {
                result.push((v1 << 2) as u8);
                i += 1;
                continue;
            }

            let v2 = decode_table[c2];

            if i + 2 < chars.len() {
                let c3 = chars[i + 2] as usize;
                if c3 >= 256 || input.as_bytes()[i + 2] == b'=' {
                    result.push((v1 << 2 | v2 >> 4) as u8);
                    result.push((v2 & 0x0f) << 4);
                    i += 2;
                    continue;
                }

                let v3 = decode_table[c3];

                if i + 3 < chars.len() {
                    let c4 = chars[i + 3] as usize;
                    if c4 >= 256 || input.as_bytes()[i + 3] == b'=' {
                        result.push((v1 << 2 | v2 >> 4) as u8);
                        result.push((v2 & 0x0f) << 4 | v3 >> 2);
                        i += 3;
                        continue;
                    }

                    let v4 = decode_table[c4];

                    result.push((v1 << 2 | v2 >> 4) as u8);
                    result.push(((v2 & 0x0f) << 4 | v3 >> 2) as u8);
                    result.push((v3 & 0x03) << 6 | v4);
                    i += 4;
                } else {
                    result.push((v1 << 2 | v2 >> 4) as u8);
                    result.push(((v2 & 0x0f) << 4 | v3 >> 2) as u8);
                    i += 3;
                }
            } else {
                result.push((v1 << 2 | v2 >> 4) as u8);
                i += 2;
            }
        } else {
            result.push((v1 << 2) as u8);
            i += 1;
        }
    }

    Ok(result)
}

/// Encrypt a value for storage (returns hex-encoded encrypted blob)
#[cfg(feature = "encryption")]
pub fn encrypt_for_storage(key: &[u8; 32], value: &str) -> String {
    match encrypt_data(key, value) {
        Ok(encrypted) => {
            // Return as hex for storage
            encrypted.chars().flat_map(|c| format!("{:02x}", c as u8)).collect()
        }
        Err(e) => {
            warn!("Encryption failed: {}", e);
            String::new()
        }
    }
}

/// Decrypt a value from storage
#[cfg(feature = "encryption")]
pub fn decrypt_from_storage(key: &[u8; 32], hex_encrypted: &str) -> Result<String, DataEncryptionError> {
    if hex_encrypted.is_empty() {
        return Ok(String::new());
    }

    // Decode from hex
    let encrypted: String = hex_encrypted.chars()
        .collect::<Vec<_>>()
        .chunks(2)
        .map(|chunk| {
            if chunk.len() == 2 {
                let byte_str: String = chunk.iter().collect();
                u8::from_str_radix(&byte_str, 16).unwrap_or(0) as char
            } else {
                '\0'
            }
        })
        .collect();

    decrypt_data(key, &encrypted)
}

#[cfg(not(feature = "encryption"))]
pub fn encrypt_data(_key: &[u8; 32], plaintext: &str) -> Result<String, DataEncryptionError> {
    // Without encryption feature, return plaintext (not secure!)
    if plaintext.is_empty() {
        Ok(String::new());
    } else {
        warn!("Data encryption not available - storing plaintext");
        Ok(plaintext.to_string())
    }
}

#[cfg(not(feature = "encryption"))]
pub fn decrypt_data(_key: &[u8; 32], encrypted: &str) -> Result<String, DataEncryptionError> {
    // Without encryption feature, return as-is (not secure!)
    warn!("Data decryption not available - returning stored value");
    Ok(encrypted.to_string())
}