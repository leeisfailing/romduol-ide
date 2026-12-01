//! Message repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// Message repository for managing message entities
pub struct MessageRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl MessageRepository {
    /// Create a new message repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save a message (insert or update)
    pub async fn save(&self, message: &romduol_types::store::MessageRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO messages (id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                session_id    = excluded.session_id,
                role          = excluded.role,
                content       = excluded.content,
                branch_id     = excluded.branch_id,
                parent_id     = excluded.parent_id,
                model         = excluded.model,
                token_count   = excluded.token_count,
                duration_ms   = excluded.duration_ms
            "#,
        )
        .bind(message.id.to_string())
        .bind(message.session_id.to_string())
        .bind(&message.role)
        .bind(serde_json::to_string(&message.content).unwrap_or_default())
        .bind(message.branch_id.to_string())
        .bind(message.parent_id.map(|p| p.to_string()))
        .bind(&message.model)
        .bind(message.token_count)
        .bind(message.duration_ms)
        .bind(message.created_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a message by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::MessageRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List messages for a session
    pub async fn list_by_session(&self, session_id: &str) -> RomduolResult<Vec<romduol_types::store::MessageRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE session_id = ? ORDER BY created_at ASC",
        )
        .bind(session_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List messages for a branch
    pub async fn list_by_branch(&self, branch_id: &str) -> RomduolResult<Vec<romduol_types::store::MessageRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE branch_id = ? ORDER BY created_at ASC",
        )
        .bind(branch_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get messages by session and branch with pagination
    pub async fn list_paginated(
        &self,
        session_id: &str,
        branch_id: &str,
        offset: i64,
        limit: i64,
    ) -> RomduolResult<Vec<romduol_types::store::MessageRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE session_id = ? AND branch_id = ? ORDER BY created_at ASC LIMIT ? OFFSET ?",
        )
        .bind(session_id)
        .bind(branch_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Count messages in a session
    pub async fn count_by_session(&self, session_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM messages WHERE session_id = ?",
        )
        .bind(session_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Count messages in a branch
    pub async fn count_by_branch(&self, branch_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM messages WHERE branch_id = ?",
        )
        .bind(branch_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Delete a message
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM messages WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete all messages for a session
    pub async fn delete_by_session(&self, session_id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM messages WHERE session_id = ?")
            .bind(session_id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Full-text search on messages for a session
    pub async fn search(&self, session_id: &str, query: &str) -> RomduolResult<Vec<romduol_types::store::MessageRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            r#"
            SELECT m.* FROM messages m
            JOIN messages_fts f ON m.id = f.rowid
            WHERE m.session_id = ? AND f.content MATCH ?
            ORDER BY rank
            "#,
        )
        .bind(session_id)
        .bind(query)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Full-text search across all messages
    pub async fn search_all(&self, query: &str) -> RomduolResult<Vec<romduol_types::store::MessageRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            r#"
            SELECT m.* FROM messages m
            JOIN messages_fts f ON m.id = f.rowid
            WHERE f.content MATCH ?
            ORDER BY rank
            "#,
        )
        .bind(query)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get latest message for a session
    pub async fn get_latest(&self, session_id: &str) -> RomduolResult<Option<romduol_types::store::MessageRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE session_id = ? ORDER BY created_at DESC LIMIT 1",
        )
        .bind(session_id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// Get messages by role
    pub async fn list_by_role(&self, session_id: &str, role: &str) -> RomduolResult<Vec<romduol_types::store::MessageRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE session_id = ? AND role = ? ORDER BY created_at ASC",
        )
        .bind(session_id)
        .bind(role)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get message with tool calls
    pub async fn get_with_tool_calls(&self, id: &str) -> RomduolResult<Option<(romduol_types::store::MessageRow, Vec<romduol_types::store::ToolCallRow>)>> {
        let message = self.get(id).await?;
        if let Some(msg) = message {
            let tool_calls = sqlx::query_as::<_, romduol_types::store::ToolCallRow>(
                "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE message_id = ? ORDER BY created_at ASC",
            )
            .bind(id)
            .fetch_all(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;
            Ok(Some((msg, tool_calls)))
        } else {
            Ok(None)
        }
    }

    /// Get child messages (replies)
    pub async fn get_children(&self, parent_id: &str) -> RomduolResult<Vec<romduol_types::store::MessageRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE parent_id = ? ORDER BY created_at ASC",
        )
        .bind(parent_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }
}