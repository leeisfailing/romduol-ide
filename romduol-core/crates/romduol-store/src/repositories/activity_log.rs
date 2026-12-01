//! Activity Log repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// Activity Log repository for managing activity log entities
pub struct ActivityLogRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl ActivityLogRepository {
    /// Create a new activity log repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save an activity log entry (insert only - activity log is append-only)
    pub async fn save(&self, activity: &romduol_types::store::ActivityLogRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO activity_log (id, session_id, event_type, event_data, created_at)
            VALUES (?, ?, ?, ?, ?)
            "#,
        )
        .bind(activity.id.to_string())
        .bind(activity.session_id.to_string())
        .bind(&activity.event_type)
        .bind(serde_json::to_string(&activity.event_data).unwrap_or_default())
        .bind(activity.created_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get activity log entries for a session
    pub async fn get_by_session(&self, session_id: &str) -> RomduolResult<Vec<romduol_types::store::ActivityLogRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ActivityLogRow>(
            "SELECT id, session_id, event_type, event_data, created_at FROM activity_log WHERE session_id = ? ORDER BY created_at ASC",
        )
        .bind(session_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get activity log entries for a session with pagination
    pub async fn get_by_session_paginated(&self, session_id: &str, offset: i64, limit: i64) -> RomduolResult<Vec<romduol_types::store::ActivityLogRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ActivityLogRow>(
            "SELECT id, session_id, event_type, event_data, created_at FROM activity_log WHERE session_id = ? ORDER BY created_at ASC LIMIT ? OFFSET ?",
        )
        .bind(session_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get activity log entries by event type
    pub async fn get_by_event_type(&self, event_type: &str) -> RomduolResult<Vec<romduol_types::store::ActivityLogRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ActivityLogRow>(
            "SELECT id, session_id, event_type, event_data, created_at FROM activity_log WHERE event_type = ? ORDER BY created_at DESC",
        )
        .bind(event_type)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List all activity log entries
    pub async fn list(&self) -> RomduolResult<Vec<romduol_types::store::ActivityLogRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ActivityLogRow>(
            "SELECT id, session_id, event_type, event_data, created_at FROM activity_log ORDER BY created_at DESC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List recent activity log entries
    pub async fn list_recent(&self, limit: i64) -> RomduolResult<Vec<romduol_types::store::ActivityLogRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::ActivityLogRow>(
            "SELECT id, session_id, event_type, event_data, created_at FROM activity_log ORDER BY created_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Count activity log entries for a session
    pub async fn count_by_session(&self, session_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM activity_log WHERE session_id = ?",
        )
        .bind(session_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Count total activity log entries
    pub async fn count(&self) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM activity_log",
        )
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Delete activity log entries for a session
    pub async fn delete_by_session(&self, session_id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM activity_log WHERE session_id = ?")
            .bind(session_id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete activity log entries older than a date
    pub async fn delete_older_than(&self, before: DateTime<Utc>) -> RomduolResult<i64> {
        let result = sqlx::query("DELETE FROM activity_log WHERE created_at < ?")
            .bind(before.to_rfc3339())
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(result.rows_affected() as i64)
    }

    /// Create a new activity log entry
    pub async fn create(
        &self,
        session_id: Uuid,
        event_type: &str,
        event_data: serde_json::Value,
    ) -> RomduolResult<romduol_types::store::ActivityLogRow> {
        let id = Uuid::v7();
        let ts = Utc::now();

        let activity = romduol_types::store::ActivityLogRow {
            id,
            session_id,
            event_type: event_type.to_string(),
            event_data,
            created_at: ts,
        };

        self.save(&activity).await?;
        Ok(activity)
    }

    /// Get distinct event types
    pub async fn get_event_types(&self) -> RomduolResult<Vec<String>> {
        let rows = sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT event_type FROM activity_log ORDER BY event_type ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get activity log stats by event type
    pub async fn get_stats_by_event_type(&self) -> RomduolResult<Vec<(String, i64)>> {
        let rows = sqlx::query(
            "SELECT event_type, COUNT(*) as count FROM activity_log GROUP BY event_type ORDER BY count DESC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        let mut results = Vec::new();
        for row in rows {
            let event_type: String = row.get("event_type");
            let count: i64 = row.get("count");
            results.push((event_type, count));
        }

        Ok(results)
    }
}