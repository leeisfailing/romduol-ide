//! Session repository

use std::collections::HashMap;

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use uuid::Uuid;
use chrono::{DateTime, Utc};

use crate::repositories::session::SessionRepository;

/// Session repository for managing session entities
pub struct SessionRepository {
    pool: Pool<Sqlite>,
}

impl SessionRepository {
    /// Create a new session repository
    pub fn new(pool: Pool<Sqlite>) -> Self {
        Self { pool }
    }

    /// Save a session (insert or update)
    pub async fn save(&self, session: &romduol_types::store::SessionRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO sessions (id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name            = excluded.name,
                mode            = excluded.mode,
                state           = excluded.state,
                provider_id     = excluded.provider_id,
                model_id        = excluded.model_id,
                context_max_tokens = excluded.context_max_tokens,
                settings        = excluded.settings,
                metadata        = excluded.metadata,
                updated_at      = excluded.updated_at,
                deleted_at      = excluded.deleted_at
            "#,
        )
        .bind(session.id.to_string())
        .bind(&session.name)
        .bind(&session.mode)
        .bind(&session.state)
        .bind(&session.provider_id)
        .bind(&session.model_id)
        .bind(session.context_max_tokens)
        .bind(serde_json::to_string(&session.settings).unwrap_or_default())
        .bind(serde_json::to_string(&session.metadata).unwrap_or_default())
        .bind(session.created_at.to_rfc3339())
        .bind(session.updated_at.to_rfc3339())
        .bind(session.deleted_at.map(|d| d.to_rfc3339()))
        .execute(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a session by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::SessionRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE id = ? AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// Get a session by ID (including soft-deleted)
    pub async fn get_with_deleted(&self, id: &str) -> RomduolResult<Option<romduol_types::store::SessionRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List all sessions (non-deleted)
    pub async fn list(&self) -> RomduolResult<Vec<romduol_types::store::SessionRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE deleted_at IS NULL ORDER BY updated_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List sessions with pagination
    pub async fn list_paginated(&self, offset: i64, limit: i64) -> RomduolResult<Vec<romduol_types::store::SessionRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE deleted_at IS NULL ORDER BY updated_at DESC LIMIT ? OFFSET ?",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Count total sessions
    pub async fn count(&self) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sessions WHERE deleted_at IS NULL",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Soft delete a session
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE sessions SET deleted_at = ?, updated_at = ? WHERE id = ?")
            .bind(&ts)
            .bind(&ts)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Hard delete a session (and all related data via CASCADE)
    pub async fn hard_delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM sessions WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update session state
    pub async fn update_state(&self, id: &str, state: &str) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE sessions SET state = ?, updated_at = ? WHERE id = ? AND deleted_at IS NULL")
            .bind(state)
            .bind(&ts)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update session settings
    pub async fn update_settings(&self, id: &str, settings: &serde_json::Value) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE sessions SET settings = ?, updated_at = ? WHERE id = ? AND deleted_at IS NULL")
            .bind(serde_json::to_string(settings).unwrap_or_default())
            .bind(&ts)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update session metadata
    pub async fn update_metadata(&self, id: &str, metadata: &serde_json::Value) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE sessions SET metadata = ?, updated_at = ? WHERE id = ? AND deleted_at IS NULL")
            .bind(serde_json::to_string(metadata).unwrap_or_default())
            .bind(&ts)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get sessions by mode
    pub async fn list_by_mode(&self, mode: &str) -> RomduolResult<Vec<romduol_types::store::SessionRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE mode = ? AND deleted_at IS NULL ORDER BY updated_at DESC",
        )
        .bind(mode)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get sessions by provider
    pub async fn list_by_provider(&self, provider_id: &str) -> RomduolResult<Vec<romduol_types::store::SessionRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE provider_id = ? AND deleted_at IS NULL ORDER BY updated_at DESC",
        )
        .bind(provider_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Search sessions by name
    pub async fn search_by_name(&self, query: &str) -> RomduolResult<Vec<romduol_types::store::SessionRow>> {
        let pattern = format!("%{}%", query);
        let rows = sqlx::query_as::<_, romduol_types::store::SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE name LIKE ? AND deleted_at IS NULL ORDER BY updated_at DESC",
        )
        .bind(&pattern)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Create a new empty session
    pub async fn create_empty(&self, name: &str, mode: &str, provider_id: &str, model_id: &str) -> RomduolResult<romduol_types::store::SessionRow> {
        let id = Uuid::v7();
        let ts = Utc::now();

        let session = romduol_types::store::SessionRow {
            id,
            name: name.to_string(),
            mode: mode.to_string(),
            state: "Created".to_string(),
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
            context_max_tokens: None,
            settings: serde_json::json!({}),
            metadata: serde_json::json!({}),
            created_at: ts,
            updated_at: ts,
            deleted_at: None,
        };

        self.save(&session).await?;
        Ok(session)
    }

    /// Get session with message count
    pub async fn get_with_message_count(&self, id: &str) -> RomduolResult<Option<(romduol_types::store::SessionRow, i64)>> {
        let row = sqlx::query(
            r#"
            SELECT s.*, COUNT(m.id) as message_count
            FROM sessions s
            LEFT JOIN messages m ON s.id = m.session_id
            WHERE s.id = ? AND s.deleted_at IS NULL
            GROUP BY s.id
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        if let Some(r) = row {
            let session: romduol_types::store::SessionRow = r.try_into()?;
            let message_count: i64 = r.get("message_count");
            Ok(Some((session, message_count)))
        } else {
            Ok(None)
        }
    }

    /// List sessions with message counts
    pub async fn list_with_message_counts(&self) -> RomduolResult<Vec<(romduol_types::store::SessionRow, i64)>> {
        let rows = sqlx::query(
            r#"
            SELECT s.*, COUNT(m.id) as message_count
            FROM sessions s
            LEFT JOIN messages m ON s.id = m.session_id
            WHERE s.deleted_at IS NULL
            GROUP BY s.id
            ORDER BY s.updated_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        let mut results = Vec::new();
        for r in rows {
            let session: romduol_types::store::SessionRow = r.try_into()?;
            let message_count: i64 = r.get("message_count");
            results.push((session, message_count));
        }

        Ok(results)
    }
}