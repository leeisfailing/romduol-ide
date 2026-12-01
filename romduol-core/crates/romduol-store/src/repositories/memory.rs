//! Memory repository (long-term conversation memory)

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// Memory repository for managing memory entries
pub struct MemoryRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl MemoryRepository {
    /// Create a new memory repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save a memory entry (insert or update)
    pub async fn save(&self, memory: &romduol_types::store::MemoryEntry) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO memories (id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                session_id      = excluded.session_id,
                category        = excluded.category,
                title           = excluded.title,
                content         = excluded.content,
                relevance_score = excluded.relevance_score,
                last_accessed   = excluded.last_accessed,
                access_count    = excluded.access_count,
                expires_at      = excluded.expires_at
            "#,
        )
        .bind(memory.id.to_string())
        .bind(memory.session_id.to_string())
        .bind(&memory.category)
        .bind(&memory.title)
        .bind(&memory.content)
        .bind(memory.relevance_score)
        .bind(memory.created_at.to_rfc3339())
        .bind(memory.last_accessed.to_rfc3339())
        .bind(memory.access_count)
        .bind(memory.expires_at.map(|d| d.to_rfc3339()))
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a memory entry by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::MemoryEntry>> {
        let row = sqlx::query_as::<_, romduol_types::store::MemoryEntry>(
            "SELECT id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at FROM memories WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List memory entries for a session
    pub async fn list_by_session(&self, session_id: &str) -> RomduolResult<Vec<romduol_types::store::MemoryEntry>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MemoryEntry>(
            "SELECT id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at FROM memories WHERE session_id = ? ORDER BY relevance_score DESC, created_at DESC",
        )
        .bind(session_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List memory entries by category
    pub async fn list_by_category(&self, session_id: &str, category: &str) -> RomduolResult<Vec<romduol_types::store::MemoryEntry>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MemoryEntry>(
            "SELECT id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at FROM memories WHERE session_id = ? AND category = ? ORDER BY relevance_score DESC, created_at DESC",
        )
        .bind(session_id)
        .bind(category)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get relevant memories for a session (above threshold)
    pub async fn get_relevant(&self, session_id: &str, min_relevance: f32) -> RomduolResult<Vec<romduol_types::store::MemoryEntry>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MemoryEntry>(
            "SELECT id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at FROM memories WHERE session_id = ? AND relevance_score >= ? AND (expires_at IS NULL OR expires_at > ?) ORDER BY relevance_score DESC, last_accessed DESC",
        )
        .bind(session_id)
        .bind(min_relevance)
        .bind(Utc::now().to_rfc3339())
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete a memory entry
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM memories WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete all memory entries for a session
    pub async fn delete_by_session(&self, session_id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM memories WHERE session_id = ?")
            .bind(session_id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Count memory entries for a session
    pub async fn count_by_session(&self, session_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM memories WHERE session_id = ?",
        )
        .bind(session_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Access a memory entry (increment access count, update last_accessed)
    pub async fn access(&self, id: &str) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE memories SET access_count = access_count + 1, last_accessed = ? WHERE id = ?")
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update relevance score
    pub async fn update_relevance(&self, id: &str, relevance_score: f32) -> RomduolResult<()> {
        sqlx::query("UPDATE memories SET relevance_score = ? WHERE id = ?")
            .bind(relevance_score)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete expired memories
    pub async fn delete_expired(&self) -> RomduolResult<u64> {
        let result = sqlx::query("DELETE FROM memories WHERE expires_at IS NOT NULL AND expires_at <= ?")
            .bind(Utc::now().to_rfc3339())
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(result.rows_affected())
    }

    /// Create a new memory entry
    pub async fn create(
        &self,
        session_id: &str,
        category: &str,
        title: &str,
        content: &str,
        relevance_score: f32,
        expires_at: Option<DateTime<Utc>>,
    ) -> RomduolResult<romduol_types::store::MemoryEntry> {
        let id = Uuid::v7();
        let ts = Utc::now();

        let memory = romduol_types::store::MemoryEntry {
            id,
            session_id: Uuid::parse_str(session_id)?,
            category: category.to_string(),
            title: title.to_string(),
            content: content.to_string(),
            relevance_score,
            created_at: ts,
            last_accessed: ts,
            access_count: 0,
            expires_at,
        };

        self.save(&memory).await?;
        Ok(memory)
    }

    /// Search memories by content (full-text search)
    pub async fn search(&self, session_id: &str, query: &str) -> RomduolResult<Vec<romduol_types::store::MemoryEntry>> {
        // Simple LIKE search for now - could be enhanced with FTS5
        let pattern = format!("%{}%", query);
        let rows = sqlx::query_as::<_, romduol_types::store::MemoryEntry>(
            "SELECT id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at FROM memories WHERE session_id = ? AND (title LIKE ? OR content LIKE ?) ORDER BY relevance_score DESC, created_at DESC",
        )
        .bind(session_id)
        .bind(&pattern)
        .bind(&pattern)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List memories with pagination
    pub async fn list_paginated(
        &self,
        session_id: &str,
        offset: i64,
        limit: i64,
    ) -> RomduolResult<Vec<romduol_types::store::MemoryEntry>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MemoryEntry>(
            "SELECT id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at FROM memories WHERE session_id = ? ORDER BY relevance_score DESC, created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(session_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }
}