//! Branch repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// Branch repository for managing branch entities
pub struct BranchRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl BranchRepository {
    /// Create a new branch repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save a branch (insert or update)
    pub async fn save(&self, branch: &romduol_types::store::BranchRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO branches (id, session_id, name, parent_branch_id, base_message_id, created_at)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                session_id       = excluded.session_id,
                name             = excluded.name,
                parent_branch_id = excluded.parent_branch_id,
                base_message_id  = excluded.base_message_id
            "#,
        )
        .bind(branch.id.to_string())
        .bind(branch.session_id.to_string())
        .bind(&branch.name)
        .bind(branch.parent_branch_id.map(|p| p.to_string()))
        .bind(branch.base_message_id.map(|p| p.to_string()))
        .bind(branch.created_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a branch by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::BranchRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::BranchRow>(
            "SELECT id, session_id, name, parent_branch_id, base_message_id, created_at FROM branches WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List branches for a session
    pub async fn list_by_session(&self, session_id: &str) -> RomduolResult<Vec<romduol_types::store::BranchRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::BranchRow>(
            "SELECT id, session_id, name, parent_branch_id, base_message_id, created_at FROM branches WHERE session_id = ? ORDER BY created_at ASC",
        )
        .bind(session_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get the main (first) branch for a session
    pub async fn get_main(&self, session_id: &str) -> RomduolResult<Option<romduol_types::store::BranchRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::BranchRow>(
            "SELECT id, session_id, name, parent_branch_id, base_message_id, created_at FROM branches WHERE session_id = ? ORDER BY created_at ASC LIMIT 1",
        )
        .bind(session_id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// Get child branches of a parent branch
    pub async fn get_children(&self, parent_branch_id: &str) -> RomduolResult<Vec<romduol_types::store::BranchRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::BranchRow>(
            "SELECT id, session_id, name, parent_branch_id, base_message_id, created_at FROM branches WHERE parent_branch_id = ? ORDER BY created_at ASC",
        )
        .bind(parent_branch_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete a branch
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM branches WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete all branches for a session
    pub async fn delete_by_session(&self, session_id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM branches WHERE session_id = ?")
            .bind(session_id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Count branches in a session
    pub async fn count_by_session(&self, session_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM branches WHERE session_id = ?",
        )
        .bind(session_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Create a new branch from a base message
    pub async fn create_from_message(
        &self,
        session_id: &str,
        name: &str,
        base_message_id: &str,
        parent_branch_id: Option<&str>,
    ) -> RomduolResult<romduol_types::store::BranchRow> {
        let id = Uuid::v7();
        let ts = Utc::now();

        let branch = romduol_types::store::BranchRow {
            id,
            session_id: Uuid::parse_str(session_id)?,
            name: name.to_string(),
            parent_branch_id: parent_branch_id.map(|s| Uuid::parse_str(s)).transpose()?,
            base_message_id: Some(Uuid::parse_str(base_message_id)?),
            created_at: ts,
        };

        self.save(&branch).await?;
        Ok(branch)
    }

    /// Get branch with message count
    pub async fn get_with_message_count(&self, id: &str) -> RomduolResult<Option<(romduol_types::store::BranchRow, i64)>> {
        let row = sqlx::query(
            r#"
            SELECT b.*, COUNT(m.id) as message_count
            FROM branches b
            LEFT JOIN messages m ON b.id = m.branch_id
            WHERE b.id = ?
            GROUP BY b.id
            "#,
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        if let Some(r) = row {
            let branch: romduol_types::store::BranchRow = r.try_into()?;
            let message_count: i64 = r.get("message_count");
            Ok(Some((branch, message_count)))
        } else {
            Ok(None)
        }
    }

    /// List branches with message counts for a session
    pub async fn list_with_message_counts(&self, session_id: &str) -> RomduolResult<Vec<(romduol_types::store::BranchRow, i64)>> {
        let rows = sqlx::query(
            r#"
            SELECT b.*, COUNT(m.id) as message_count
            FROM branches b
            LEFT JOIN messages m ON b.id = m.branch_id
            WHERE b.session_id = ?
            GROUP BY b.id
            ORDER BY b.created_at ASC
            "#,
        )
        .bind(session_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        let mut results = Vec::new();
        for r in rows {
            let branch: romduol_types::store::BranchRow = r.try_into()?;
            let message_count: i64 = r.get("message_count");
            results.push((branch, message_count));
        }

        Ok(results)
    }
}