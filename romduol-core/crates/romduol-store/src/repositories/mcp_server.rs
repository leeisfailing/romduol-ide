//! MCP Server repository

use romduol_types::{RomduolError, RomduolResult};
use sqlx::{Pool, Sqlite, Row};
use std::sync::Arc;
use chrono::{DateTime, Utc};

/// MCP Server repository for managing MCP server entities
pub struct MCPServerRepository {
    pool: Arc<Pool<Sqlite>>,
}

impl MCPServerRepository {
    /// Create a new MCP server repository
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }

    /// Save an MCP server (insert or update)
    pub async fn save(&self, server: &romduol_types::store::MCPServerRow) -> RomduolResult<()> {
        sqlx::query(
            r#"
            INSERT INTO mcp_servers (id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name             = excluded.name,
                transport_type   = excluded.transport_type,
                transport_config = excluded.transport_config,
                enabled          = excluded.enabled,
                timeout_ms       = excluded.timeout_ms,
                max_retries      = excluded.max_retries,
                sandbox_json     = excluded.sandbox_json,
                connected        = excluded.connected,
                last_error       = excluded.last_error,
                updated_at       = excluded.update_at
            "#,
        )
        .bind(&server.id)
        .bind(&server.name)
        .bind(&server.transport_type)
        .bind(serde_json::to_string(&server.transport_config).unwrap_or_default())
        .bind(server.enabled)
        .bind(server.timeout_ms)
        .bind(server.max_retries)
        .bind(serde_json::to_string(&server.sandbox_json).unwrap_or_default())
        .bind(server.connected)
        .bind(&server.last_error)
        .bind(server.created_at.to_rfc3339())
        .bind(server.updated_at.to_rfc3339())
        .execute(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Get an MCP server by ID
    pub async fn get(&self, id: &str) -> RomduolResult<Option<romduol_types::store::MCPServerRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::MCPServerRow>(
            "SELECT id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at FROM mcp_servers WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// Get an MCP server by name
    pub async fn get_by_name(&self, name: &str) -> RomduolResult<Option<romduol_types::store::MCPServerRow>> {
        let row = sqlx::query_as::<_, romduol_types::store::MCPServerRow>(
            "SELECT id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at FROM mcp_servers WHERE name = ?",
        )
        .bind(name)
        .fetch_optional(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(row)
    }

    /// List all MCP servers
    pub async fn list(&self) -> RomduolResult<Vec<romduol_types::store::MCPServerRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MCPServerRow>(
            "SELECT id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at FROM mcp_servers ORDER BY name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List enabled MCP servers
    pub async fn list_enabled(&self) -> RomduolResult<Vec<romduol_types::store::MCPServerRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MCPServerRow>(
            "SELECT id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at FROM mcp_servers WHERE enabled = 1 ORDER BY name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List connected MCP servers
    pub async fn list_connected(&self) -> RomduolResult<Vec<romduol_types::store::MCPServerRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MCPServerRow>(
            "SELECT id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at FROM mcp_servers WHERE connected = 1 ORDER BY name ASC",
        )
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// List MCP servers by transport type
    pub async fn list_by_transport(&self, transport_type: &str) -> RomduolResult<Vec<romduol_types::store::MCPServerRow>> {
        let rows = sqlx::query_as::<_, romduol_types::store::MCPServerRow>(
            "SELECT id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at FROM mcp_servers WHERE transport_type = ? ORDER BY name ASC",
        )
        .bind(transport_type)
        .fetch_all(&*self.pool)
        .await
        .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(rows)
    }

    /// Delete an MCP server
    pub async fn delete(&self, id: &str) -> RomduolResult<()> {
        sqlx::query("DELETE FROM mcp_servers WHERE id = ?")
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update enabled status
    pub async fn set_enabled(&self, id: &str, enabled: bool) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE mcp_servers SET enabled = ?, updated_at = ? WHERE id = ?")
            .bind(enabled)
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update connection status
    pub async fn set_connected(&self, id: &str, connected: bool, last_error: Option<&str>) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE mcp_servers SET connected = ?, last_error = ?, updated_at = ? WHERE id = ?")
            .bind(connected)
            .bind(last_error)
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update transport config
    pub async fn update_transport_config(&self, id: &str, transport_config: &serde_json::Value) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE mcp_servers SET transport_config = ?, updated_at = ? WHERE id = ?")
            .bind(serde_json::to_string(transport_config).unwrap_or_default())
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update sandbox config
    pub async fn update_sandbox(&self, id: &str, sandbox_json: &serde_json::Value) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE mcp_servers SET sandbox_json = ?, updated_at = ? WHERE id = ?")
            .bind(serde_json::to_string(sandbox_json).unwrap_or_default())
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Update timeout
    pub async fn update_timeout(&self, id: &str, timeout_ms: i64) -> RomduolResult<()> {
        let ts = Utc::now().to_rfc3339();
        sqlx::query("UPDATE mcp_servers SET timeout_ms = ?, updated_at = ? WHERE id = ?")
            .bind(timeout_ms)
            .bind(&ts)
            .bind(id)
            .execute(&*self.pool)
            .await
            .map_err(|e| RomduolError::Store(e.into()))?;

        Ok(())
    }

    /// Create a new MCP server
    pub async fn create(
        &self,
        id: &str,
        name: &str,
        transport_type: &str,
        transport_config: serde_json::Value,
        enabled: bool,
        timeout_ms: i64,
        max_retries: i64,
        sandbox_json: serde_json::Value,
    ) -> RomduolResult<romduol_types::store::MCPServerRow> {
        let ts = Utc::now();

        let server = romduol_types::store::MCPServerRow {
            id: id.to_string(),
            name: name.to_string(),
            transport_type: transport_type.to_string(),
            transport_config,
            enabled,
            timeout_ms,
            max_retries,
            sandbox_json,
            connected: false,
            last_error: None,
            created_at: ts,
            updated_at: ts,
        };

        self.save(&server).await?;
        Ok(server)
    }
}