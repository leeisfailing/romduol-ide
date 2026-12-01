//! Provider repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use chrono::{DateTime, Utc};

/// Provider repository for managing LLM provider entities
pub struct ProviderRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl ProviderRepository {
    /// Create a new provider repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save a provider (insert or update)
    pub async fn save(&self, provider: &romduol_types::store::ProviderRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO providers (id, name, api_key_encrypted, base_url, config_json, enabled, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name              = excluded.name,
                api_key_encrypted = excluded.api_key_encrypted,
                base_url          = excluded.base_url,
                config_json       = excluded.config_json,
                enabled           = excluded.enabled,
                updated_at        = excluded.updated_at
            "#,
        )
        .bind(&provider.id)
        .bind(&provider.name)
        .bind(&provider.api_key_encrypted)
        .bind(&provider.base_url)
        .bind(serde_json::to_string(&provider.config_json).unwrap_or_default())
        .bind(provider.enabled)
        .bind(provider.created_at.to_rfc3339())
        .bind(provider.updated_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a provider by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::ProviderRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::ProviderRow>(
            "SELECT id, name, api_key_encrypted, base_url, config_json, enabled, created_at, updated_at FROM providers WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// Get a provider by name
    pub async fn get_by_name(&self, name: &str) -> RomduolResult<Option<romduol_types::store::ProviderRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::ProviderRow>(
            "SELECT id, name, api_key_encrypted, base_url, config_json, enabled, created_at, updated_at FROM providers WHERE name = ?",
        )
        .bind(name)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List all providers
    pub async fn list(&self) -> RomduolResult<Vec<romduol_types::store::ProviderRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ProviderRow>(
            "SELECT id, name, api_key_encrypted, base_url, config_json, enabled, created_at, updated_at FROM providers ORDER BY name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List enabled providers
    pub async fn list_enabled(&self) -> RomduolResult<Vec<romduol_types::store::ProviderRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ProviderRow>(
            "SELECT id, name, api_key_encrypted, base_url, config_json, enabled, created_at, updated_at FROM providers WHERE enabled = 1 ORDER BY name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete a provider
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM providers WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update provider enabled status
    pub async fn set_enabled(&self, id: &str, enabled: bool) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE providers SET enabled = ?, updated_at = ? WHERE id = ?")
            .bind(enabled)
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update API key
    pub async fn update_api_key(&self, id: &str, api_key_encrypted: &str) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE providers SET api_key_encrypted = ?, updated_at = ? WHERE id = ?")
            .bind(api_key_encrypted)
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update provider config
    pub async fn update_config(&self, id: &str, config_json: &serde_json::Value) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE providers SET config_json = ?, updated_at = ? WHERE id = ?")
            .bind(serde_json::to_string(config_json).unwrap_or_default())
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update base URL
    pub async fn update_base_url(&self, id: &str, base_url: &str) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE providers SET base_url = ?, updated_at = ? WHERE id = ?")
            .bind(base_url)
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Create a new provider
    pub async fn create(
        &self,
        id: &str,
        name: &str,
        api_key_encrypted: Option<&str>,
        base_url: Option<&str>,
        config_json: serde_json::Value,
        enabled: bool,
    ) -> RomduolResult<romduol_types::store::ProviderRow> {
        let ts = Utc::now();

        let provider = romduol_types::store::ProviderRow {
            id: id.to_string(),
            name: name.to_string(),
            api_key_encrypted: api_key_encrypted.map(|s| s.to_string()),
            base_url: base_url.map(|s| s.to_string()),
            config_json,
            enabled,
            created_at: ts,
            updated_at: ts,
        };

        self.save(&provider).await?;
        Ok(provider)
    }
}