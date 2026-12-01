//! Tool call repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// Tool call repository for managing tool call entities
pub struct ToolCallRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl ToolCallRepository {
    /// Create a new tool call repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save a tool call (insert or update)
    pub async fn save(&self, tool_call: &romduol_types::store::ToolCallRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO tool_calls (id, message_id, call_id, tool_name, arguments, result, success, error, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                message_id  = excluded.message_id,
                call_id     = excluded.call_id,
                tool_name   = excluded.tool_name,
                arguments   = excluded.arguments,
                result      = excluded.result,
                success     = excluded.success,
                error       = excluded.error
            "#,
        )
        .bind(tool_call.id.to_string())
        .bind(tool_call.message_id.to_string())
        .bind(&tool_call.call_id)
        .bind(&tool_call.tool_name)
        .bind(serde_json::to_string(&tool_call.arguments).unwrap_or_default())
        .bind(serde_json::to_string(&tool_call.result).unwrap_or_default())
        .bind(tool_call.success)
        .bind(&tool_call.error)
        .bind(tool_call.created_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a tool call by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::ToolCallRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::ToolCallRow>(
            "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List tool calls for a message
    pub async fn list_by_message(&self, message_id: &str) -> RomduolResult<Vec<romduol_types::store::ToolCallRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ToolCallRow>(
            "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE message_id = ? ORDER BY created_at ASC",
        )
        .bind(message_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List tool calls by tool name
    pub async fn list_by_tool_name(&self, tool_name: &str) -> RomduolResult<Vec<romduol_types::store::ToolCallRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ToolCallRow>(
            "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE tool_name = ? ORDER BY created_at DESC",
        )
        .bind(tool_name)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete a tool call
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM tool_calls WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete all tool calls for a message
    pub async fn delete_by_message(&self, message_id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM tool_calls WHERE message_id = ?")
            .bind(message_id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Count tool calls for a message
    pub async fn count_by_message(&self, message_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM tool_calls WHERE message_id = ?",
        )
        .bind(message_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Get successful tool calls
    pub async fn list_successful(&self, message_id: &str) -> RomduolResult<Vec<romduol_types::store::ToolCallRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ToolCallRow>(
            "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE message_id = ? AND success = 1 ORDER BY created_at ASC",
        )
        .bind(message_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get failed tool calls
    pub async fn list_failed(&self, message_id: &str) -> RomduolResult<Vec<romduol_types::store::ToolCallRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ToolCallRow>(
            "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE message_id = ? AND success = 0 ORDER BY created_at ASC",
        )
        .bind(message_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get tool call by call_id
    pub async fn get_by_call_id(&self, call_id: &str) -> RomduolResult<Option<romduol_types::store::ToolCallRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::ToolCallRow>(
            "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE call_id = ?",
        )
        .bind(call_id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List tool calls with pagination
    pub async fn list_paginated(
        &self,
        message_id: &str,
        offset: i64,
        limit: i64,
    ) -> RomduolResult<Vec<romduol_types::store::ToolCallRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ToolCallRow>(
            "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE message_id = ? ORDER BY created_at ASC LIMIT ? OFFSET ?",
        )
        .bind(message_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }
}