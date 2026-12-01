//! Settings repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use chrono::{DateTime, Utc};

/// Settings repository for managing application settings
pub struct SettingsRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl SettingsRepository {
    /// Create a new settings repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save a setting (insert or update)
    pub async fn save(&self, key: &str, value: &serde_json::Value) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO app_settings (key, value, updated_at)
            VALUES (?, ?, ?)
            ON CONFLICT(key) DO UPDATE SET
                value      = excluded.value,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(key)
        .bind(serde_json::to_string(value).unwrap_or_default())
        .bind(&ts)
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a setting by key
    pub async fn get(&self, key: &str) -> RomduolResult<Option<serde_json::Value>> {
        let row = sqlx::query(
            "SELECT value FROM app_settings WHERE key = ?",
        )
        .bind(key)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        if let Some(row) = row {
            let value_str: String = row.try_get("value")?;
            let value = serde_json::from_str(&value_str).unwrap_or(serde_json::Value::Null);
            Ok(Some(value))
        } else {
            Ok(None)
        }
    }

    /// Get a setting as a specific type
    pub async fn get_typed<T: serde::de::DeserializeOwned>(&self, key: &str) -> RomduolResult<Option<T>> {
        let value = self.get(key).await?;
        Ok(value.and_then(|v| serde_json::from_value(v).ok()))
    }

    /// Get all settings
    pub async fn list(&self) -> RomduolResult<Vec<romduol_types::store::AppSettingsRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::AppSettingsRow>(
            "SELECT key, value, updated_at FROM app_settings ORDER BY key ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete a setting
    pub async fn delete(&self, key: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM app_settings WHERE key = ?")
            .bind(key)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete all settings
    pub async fn clear(&self) -> RomduolResult<()> {
        sqlx::query("DELETE FROM app_settings")
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Check if a setting exists
    pub async fn exists(&self, key: &str) -> RomduolResult<bool> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM app_settings WHERE key = ?",
        )
        .bind(key)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count > 0)
    }

    /// Get multiple settings at once
    pub async fn get_multiple(&self, keys: &[&str]) -> RomduolResult<Vec<(String, serde_json::Value)>> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }

        let placeholders = keys.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let query = format!("SELECT key, value FROM app_settings WHERE key IN ({})", placeholders);
        let mut q = sqlx::query(&query);
        for key in keys {
            q = q.bind(*key);
        }

        let rows = q.fetch_all(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        let mut results = Vec::new();
        for row in rows {
            let key: String = row.try_get("key")?;
            let value_str: String = row.try_get("value")?;
            let value = serde_json::from_str(&value_str).unwrap_or(serde_json::Value::Null);
            results.push((key, value));
        }

        Ok(results)
    }

    /// Set multiple settings at once
    pub async fn set_multiple(&self, settings: &[(String, serde_json::Value)]) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        let mut tx = self.pool.begin().await.map_err(|e| RomduolError::Store(e.into()))?;

        for (key, value) in settings {
            sqlx::query(
                r#"
                INSERT INTO app_settings (key, value, updated_at)
                VALUES (?, ?, ?)
                ON CONFLICT(key) DO UPDATE SET
                    value      = excluded.value,
                    updated_at = excluded.updated_at
                "#,
            )
            .bind(key)
            .bind(serde_json::to_string(value).unwrap_or_default())
            .bind(&ts)
            .execute(&mut *tx)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;
        }

        tx.commit().await.map_err(|e| RomduolError::Store(e.into()))?;
        Ok(())
    }
}