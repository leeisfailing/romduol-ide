//! MCP Server management module
//!
//! Re-exports the Database methods for MCP server and tool operations.

use crate::Database;
use romduol_types::store::{MCPServerRow, MCPTraitRow};
use romduol_types::RomduolError;

impl Database {
    /// Save or update an MCP server
    pub async fn save_mcp_server(&self, server: &MCPServerRow) -> Result<(), RomduolError> {
        self.save_mcp_server(server).await
    }

    /// Get an MCP server by ID
    pub async fn get_mcp_server(&self, id: &str) -> Result<Option<MCPServerRow>, RomduolError> {
        self.get_mcp_server(id).await
    }

    /// List all MCP servers
    pub async fn list_mcp_servers(&self) -> Result<Vec<MCPServerRow>, RomduolError> {
        self.list_mcp_servers().await
    }

    /// Save or update an MCP tool
    pub async fn save_mcp_tool(&self, tool: &MCPTraitRow) -> Result<(), RomduolError> {
        self.save_mcp_tool(tool).await
    }

    /// Get MCP tools for a server
    pub async fn get_mcp_tools(&self, server_id: &str) -> Result<Vec<MCPTraitRow>, RomduolError> {
        self.get_mcp_tools(server_id).await
    }
}