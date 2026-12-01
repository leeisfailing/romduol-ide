//! MCP Tool repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// MCP Tool repository for managing MCP tool entities
pub struct MCPToolRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl MCPToolRepository {
    /// Create a new MCP tool repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save an MCP tool (insert or update)
    pub async fn save(&self, tool: &romduol_types::store::MCPTraitRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO mcp_tools (id, server_id, name, description, input_schema, created_at)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                server_id     = excluded.server_id,
                name          = excluded.name,
                description   = excluded.description,
                input_schema  = excluded.input_schema
            "#,
        )
        .bind(tool.id.to_string())
        .bind(&tool.server_id)
        .bind(&tool.name)
        .bind(&tool.description)
        .bind(serde_json::to_string(&tool.input_schema).unwrap_or_default())
        .bind(tool.created_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get an MCP tool by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::MCPTraitRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::MCPTraitRow>(
            "SELECT id, server_id, name, description, input_schema, created_at FROM mcp_tools WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List MCP tools for a server
    pub async fn list_by_server(&self, server_id: &str) -> RomduolResult<Vec<romduol_types::store::MCPTraitRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MCPTraitRow>(
            "SELECT id, server_id, name, description, input_schema, created_at FROM mcp_tools WHERE server_id = ? ORDER BY name ASC",
        )
        .bind(server_id)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List all MCP tools
    pub async fn list(&self) -> RomduolResult<Vec<romduol_types::store::MCPTraitRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MCPTraitRow>(
            "SELECT id, server_id, name, description, input_schema, created_at FROM mcp_tools ORDER BY server_id ASC, name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete an MCP tool
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM mcp_tools WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Delete all MCP tools for a server
    pub async fn delete_by_server(&self, server_id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM mcp_tools WHERE server_id = ?")
            .bind(server_id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Count MCP tools for a server
    pub async fn count_by_server(&self, server_id: &str) -> RomduolResult<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM mcp_tools WHERE server_id = ?",
        )
        .bind(server_id)
        .fetch_one(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(count)
    }

    /// Search MCP tools by name
    pub async fn search(&self, query: &str) -> RomduolResult<Vec<romduol_types::store::MCPTraitRow>> {
        let pattern = format!("%{}%", query);
        let rows = sqlx::query_as::<_, romduol_types::store::MCPTraitRow>(
            "SELECT id, server_id, name, description, input_schema, created_at FROM mcp_tools WHERE name LIKE ? OR description LIKE ? ORDER BY name ASC",
        )
        .bind(&pattern)
        .bind(&pattern)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Get MCP tool by name and server
    pub async fn get_by_name_and_server(&self, server_id: &str, name: &str) -> RomduolResult<Option<romduol_types::store::MCPTraitRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::MCPTraitRow>(
            "SELECT id, server_id, name, description, input_schema, created_at FROM mcp_tools WHERE server_id = ? AND name = ?",
        )
        .bind(server_id)
        .bind(name)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// Create a new MCP tool
    pub async fn create(
        &self,
        server_id: &str,
        name: &str,
        description: &str,
        input_schema: serde_json::Value,
    ) -> RomduolResult<romduol_types::store::MCPTraitRow> {
        let id = Uuid::v7();
        let ts = Utc::now();

        let tool = romduol_types::store::MCPTraitRow {
            id,
            server_id: server_id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            input_schema,
            created_at: ts,
        };

        self.save(&tool).await?;
        Ok(tool)
    }
}