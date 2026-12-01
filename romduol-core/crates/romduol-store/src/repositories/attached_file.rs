//! Attached file repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// Attached file repository for managing attached file entities
pub struct AttachedFileRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl AttachedFileRepository {
    /// Create a new attached file repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save an attached file (insert or update)
    pub async fn save(&self, file: &romduol_types::store::AttachedFileRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO attached_files (id, session_id, path, content_hash, language_id, added_at)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                session_id    = excluded.session_id,
                path          = excluded.path,
                content_hash  = excluded.content_hash,
                language_id   = excluded.language_id
            "#,
        )
        .bind(file.id.to_string())
        .bind(file.session_id.to_string())
        .bind(&file.path)
        .bind(&file.content_hash)
        .bind(&file.language_id)
        .bind(file.added_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get an attached file by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::AttachedFileRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::AttachedFileRow>(
            "SELECT id, session_id, path, content_hash, language_id, added_at FROM attached_files WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List attached files for a session
    pub async fn list_by_session(&self, session_id: &str) -> RomduolResult<Vec<romduol_types::store::AttachedFileRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::AttachedFileRow>(
            "SELECT id, session_id, path, content_hash, language_id, added_at FROM attached_files WHERE session_id = ? ORDER BY added_at ASC",
        )
        .bind(session_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get attached file by path and session
    pub async fn get_by_path(&self, session_id: &str, path: &str) -> RomduolResult<Option<romduol_types::store::AttachedFileRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::AttachedFileRow>(
            "SELECT id, session_id, path, content_hash, language_id, added_at FROM attached_files WHERE session_id = ? AND path = ?",
        )
        .bind(session_id)
        .bind(path)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// Delete an attached file
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM attached_files WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete all attached files for a session
    pub async fn delete_by_session(&self, session_id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM attached_files WHERE session_id = ?")
            .bind(session_id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Count attached files for a session
    pub async fn count_by_session(&self, session_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM attached_files WHERE session_id = ?",
        )
        .bind(session_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Update content hash
    pub async fn update_content_hash(&self, id: &str, content_hash: &str) -> RomduolResult<()> {
        sqlx::query("UPDATE attached_files SET content_hash = ? WHERE id = ?")
            .bind(content_hash)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// List attached files by language
    pub async fn list_by_language(&self, session_id: &str, language_id: &str) -> RomduolResult<Vec<romduol_types::store::AttachedFileRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::AttachedFileRow>(
            "SELECT id, session_id, path, content_hash, language_id, added_at FROM attached_files WHERE session_id = ? AND language_id = ? ORDER BY added_at ASC",
        )
        .bind(session_id)
        .bind(language_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Create a new attached file
    pub async fn create(
        &self,
        session_id: &str,
        path: &str,
        content_hash: Option<&str>,
        language_id: Option<&str>,
    ) -> RomduolResult<romduol_types::store::AttachedFileRow> {
        let id = Uuid::v7();
        let ts = Utc::now();

        let file = romduol_types::store::AttachedFileRow {
            id,
            session_id: Uuid::parse_str(session_id)?,
            path: path.to_string(),
            content_hash: content_hash.map(|s| s.to_string()),
            language_id: language_id.map(|s| s.to_string()),
            added_at: ts,
        };

        self.save(&file).await?;
        Ok(file)
    }
}