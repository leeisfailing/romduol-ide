//! Model repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use chrono::{DateTime, Utc};

/// Model repository for managing LLM model entities
pub struct ModelRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl ModelRepository {
    /// Create a new model repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save a model (insert or update)
    pub async fn save(&self, model: &romduol_types::store::ModelRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO models (id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                provider_id              = excluded.provider_id,
                name                     = excluded.name,
                max_context_tokens       = excluded.max_context_tokens,
                supports_streaming       = excluded.supports_streaming,
                supports_tools           = excluded.supports_tools,
                supports_vision          = excluded.supports_vision,
                supports_reasoning       = excluded.supports_reasoning,
                pricing_input_per_million = excluded.pricing_input_per_million,
                pricing_output_per_million = excluded.pricing_output_per_million,
                cached                   = excluded.cached
            "#,
        )
        .bind(&model.id)
        .bind(&model.provider_id)
        .bind(&model.name)
        .bind(model.max_context_tokens)
        .bind(model.supports_streaming)
        .bind(model.supports_tools)
        .bind(model.supports_vision)
        .bind(model.supports_reasoning)
        .bind(model.pricing_input_per_million)
        .bind(model.pricing_output_per_million)
        .bind(model.cached)
        .bind(model.created_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a model by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::ModelRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List all models
    pub async fn list(&self) -> RomduolResult<Vec<romduol_types::store::ModelRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models ORDER BY provider_id ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List models for a provider
    pub async fn list_by_provider(&self, provider_id: &str) -> RomduolResult<Vec<romduol_types::store::ModelRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE provider_id = ? ORDER BY name ASC",
        )
        .bind(provider_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List cached (registered) models
    pub async fn list_cached(&self) -> RomduolResult<Vec<romduol_types::store::ModelRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE cached = 1 ORDER BY provider_id ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List models supporting streaming
    pub async fn list_streaming(&self) -> RomduolResult<Vec<romduol_types::store::ModelRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE supports_streaming = 1 ORDER BY provider_id ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List models supporting tools
    pub async fn list_tool_support(&self) -> RomduolResult<Vec<romduol_types::store::ModelRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE supports_tools = 1 ORDER BY provider_id ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List models supporting vision
    pub async fn list_vision(&self) -> RomduolResult<Vec<romduol_types::store::ModelRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE supports_vision = 1 ORDER BY provider_id ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List models supporting reasoning
    pub async fn list_reasoning(&self) -> RomduolResult<Vec<romduol_types::store::ModelRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE supports_reasoning = 1 ORDER BY provider_id ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete a model
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM models WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete all models for a provider
    pub async fn delete_by_provider(&self, provider_id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM models WHERE provider_id = ?")
            .bind(provider_id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Count models for a provider
    pub async fn count_by_provider(&self, provider_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM models WHERE provider_id = ?",
        )
        .bind(provider_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Update cached status
    pub async fn set_cached(&self, id: &str, cached: bool) -> RomduolResult<()> {
        sqlx::query("UPDATE models SET cached = ? WHERE id = ?")
            .bind(cached)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update pricing
    pub async fn update_pricing(&self, id: &str, input_per_million: Option<f64>, output_per_million: Option<f64>) -> RomduolResult<()> {
        sqlx::query("UPDATE models SET pricing_input_per_million = ?, pricing_output_per_million = ? WHERE id = ?")
            .bind(input_per_million)
            .bind(output_per_million)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Create a new model
    pub async fn create(
        &self,
        id: &str,
        provider_id: &str,
        name: &str,
        max_context_tokens: i64,
        supports_streaming: bool,
        supports_tools: bool,
        supports_vision: bool,
        supports_reasoning: bool,
        pricing_input_per_million: Option<f64>,
        pricing_output_per_million: Option<f64>,
        cached: bool,
    ) -> RomduolResult<romduol_types::store::ModelRow> {
        let ts = Utc::now();

        let model = romduol_types::store::ModelRow {
            id: id.to_string(),
            provider_id: provider_id.to_string(),
            name: name.to_string(),
            max_context_tokens,
            supports_streaming,
            supports_tools,
            supports_vision,
            supports_reasoning,
            pricing_input_per_million,
            pricing_output_per_million,
            cached,
            created_at: ts,
        };

        self.save(&model).await?;
        Ok(model)
    }

    /// Get model by name and provider
    pub async fn get_by_name_and_provider(&self, provider_id: &str, name: &str) -> RomduolResult<Option<romduol_types::store::ModelRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE provider_id = ? AND name = ?",
        )
        .bind(provider_id)
        .bind(name)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }
}