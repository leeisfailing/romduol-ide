//! Skill repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use chrono::{DateTime, Utc};

/// Skill repository for managing skill entities
pub struct SkillRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl SkillRepository {
    /// Create a new skill repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save a skill (insert or update)
    pub async fn save(&self, skill: &romduol_types::store::SkillRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO skills (id, name, description, manifest_json, source_path, version, category, enabled, installed_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name           = excluded.name,
                description    = excluded.description,
                manifest_json  = excluded.manifest_json,
                source_path    = excluded.source_path,
                version        = excluded.version,
                category       = excluded.category,
                enabled        = excluded.enabled
            "#,
        )
        .bind(&skill.id)
        .bind(&skill.name)
        .bind(&skill.description)
        .bind(serde_json::to_string(&skill.manifest_json).unwrap_or_default())
        .bind(&skill.source_path)
        .bind(&skill.version)
        .bind(&skill.category)
        .bind(skill.enabled)
        .bind(skill.installed_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get a skill by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::SkillRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::SkillRow>(
            "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// Get a skill by name
    pub async fn get_by_name(&self, name: &str) -> RomduolResult<Option<romduol_types::store::SkillRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::SkillRow>(
            "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE name = ?",
        )
        .bind(name)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List all skills
    pub async fn list(&self) -> RomduolResult<Vec<romduol_types::store::SkillRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::SkillRow>(
            "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills ORDER BY category ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List enabled skills
    pub async fn list_enabled(&self) -> RomduolResult<Vec<romduol_types::store::SkillRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::SkillRow>(
            "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE enabled = 1 ORDER BY category ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List skills by category
    pub async fn list_by_category(&self, category: &str) -> RomduolResult<Vec<romduol_types::store::SkillRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::SkillRow>(
            "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE category = ? ORDER BY name ASC",
        )
        .bind(category)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List skills by source path
    pub async fn list_by_source_path(&self, source_path: &str) -> RomduolResult<Vec<romduol_types::store::SkillRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::SkillRow>(
            "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE source_path = ? ORDER BY name ASC",
        )
        .bind(source_path)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete a skill
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM skills WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update enabled status
    pub async fn set_enabled(&self, id: &str, enabled: bool) -> RomduolResult<()> {
        sqlx::query("UPDATE skills SET enabled = ? WHERE id = ?")
            .bind(enabled)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update skill version
    pub async fn update_version(&self, id: &str, version: &str) -> RomduolResult<()> {
        sqlx::query("UPDATE skills SET version = ? WHERE id = ?")
            .bind(version)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update manifest
    pub async fn update_manifest(&self, id: &str, manifest_json: &serde_json::Value) -> RomduolResult<()> {
        sqlx::query("UPDATE skills SET manifest_json = ? WHERE id = ?")
            .bind(serde_json::to_string(manifest_json).unwrap_or_default())
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Create a new skill
    pub async fn create(
        &self,
        id: &str,
        name: &str,
        description: &str,
        manifest_json: serde_json::Value,
        source_path: &str,
        version: &str,
        category: &str,
        enabled: bool,
    ) -> RomduolResult<romduol_types::store::SkillRow> {
        let ts = Utc::now();

        let skill = romduol_types::store::SkillRow {
            id: id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            manifest_json,
            source_path: source_path.to_string(),
            version: version.to_string(),
            category: category.to_string(),
            enabled,
            installed_at: ts,
        };

        self.save(&skill).await?;
        Ok(skill)
    }

    /// Count skills by category
    pub async fn count_by_category(&self, category: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM skills WHERE category = ?",
        )
        .bind(category)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Search skills by name or description
    pub async fn search(&self, query: &str) -> RomduolResult<Vec<romduol_types::store::SkillRow>> {
        let pattern = format!("%{}%", query);
        let rows = sqlx::query_as::<_, romduol_types::store::SkillRow>(
            "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE name LIKE ? OR description LIKE ? ORDER BY category ASC, name ASC",
        )
        .bind(&pattern)
        .bind(&pattern)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get distinct categories
    pub async fn get_categories(&self) -> RomduolResult<Vec<String>> {
        let rows = sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT category FROM skills ORDER BY category ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }
}