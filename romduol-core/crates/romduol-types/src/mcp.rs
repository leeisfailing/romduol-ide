//! MCP (Model Context Protocol) server configuration types

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// Transport layer for MCP servers
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransportType {
    Stdio,
    SSE,
    WebSocket,
}

/// Server transport configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "lowercase")]
pub enum TransportConfig {
    Stdio { command: String, args: Vec<String>, env: Option<HashMap<String, String>> },
    SSE { url: String },
    WebSocket { url: String },
}

impl TransportConfig {
    pub fn kind(&self) -> TransportType {
        match self {
            Self::Stdio { .. } => TransportType::Stdio,
            Self::SSE { .. } => TransportType::SSE,
            Self::WebSocket { .. } => TransportType::WebSocket,
        }
    }
}

/// MCP server capabilities from specification
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServerCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompts: Option<PromptCapability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<ToolCapability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourceCapability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sampling: Option<SamplingCapability>,
}

/// Prompt capability
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PromptCapability {}

/// Tool capability
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolCapability {}

/// Resource capability
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResourceCapability {}

/// Sampling capability (provider-side model requests)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SamplingCapability {}

/// Root URI that MCP servers can access
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Root {
    pub uri: String,
    pub name: Option<String>,
}

/// Complete MCP server configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MCPServerConfig {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub transport: TransportConfig,
    pub enabled: bool,
    pub capabilities: ServerCapabilities,
    pub timeout_ms: u64,
    pub max_retries: u32,
    pub roots: Vec<Root>,
    pub sandbox: SandboxProfile,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub extra: HashMap<String, serde_json::Value>,
}

/// Sandbox profile restricting what MCP servers can access
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxProfile {
    /// Whether network access is allowed
    pub allow_network: bool,
    /// Allowed filesystem paths (whitelist)
    pub allowed_paths: Vec<String>,
    /// Blocked filesystem paths
    pub blocked_paths: Vec<String>,
    /// Allowed environment variables (wildcards supported)
    pub allowed_env: Vec<String>,
    /// Blocklisted environment variables
    pub blocklist_env: Vec<String>,
    /// Max process execution time in seconds
    pub max_execution_time_secs: u64,
    /// Whether to isolate stdout/stderr
    pub isolate_io: bool,
    /// Additional platform-specific restrictions
    pub custom: HashMap<String, serde_json::Value>,
}

impl Default for SandboxProfile {
    fn default() -> Self {
        Self {
            allow_network: false,
            allowed_paths: vec![],
            blocked_paths: vec![],
            allowed_env: vec!["PATH".to_string(), "HOME".to_string(), "USERPROFILE".to_string()],
            blocklist_env: vec!["PASSWORD".to_string(), "SECRET".to_string(), "API_KEY".to_string()],
            max_execution_time_secs: 30,
            isolate_io: true,
            custom: HashMap::new(),
        }
    }
}

impl Default for MCPServerConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: None,
            transport: TransportConfig::Stdio {
                command: String::new(),
                args: vec![],
                env: None,
            },
            enabled: false,
            capabilities: ServerCapabilities::default(),
            timeout_ms: 30_000,
            max_retries: 3,
            roots: vec![],
            sandbox: SandboxProfile::default(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            extra: HashMap::new(),
        }
    }
}

/// Reference to an MCP server (used in sessions without full config)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MCPServerRef {
    pub id: String,
    pub name: String,
    pub version: String,
    pub capabilities: ServerCapabilities,
    pub status: MCPStatus,
}

/// MCP server connection status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MCPStatus {
    Disconnected,
    Connecting,
    Connected,
    Error(String),
}

/// Tool definition as reported by MCP server
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MCPTool {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value, // JSON Schema
}

/// Argument/value passed to an MCP tool call
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MCPArgument {
    pub name: String,
    pub value: serde_json::Value,
}

/// Call MCP tool request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallMCPToolRequest {
    pub server_id: String,
    pub tool_name: String,
    pub arguments: Vec<MCPArgument>,
}

/// Result of calling an MCP tool
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallMCPToolResult {
    pub success: bool,
    pub output: Option<serde_json::Value>,
    pub error: Option<String>,
}

/// List available tools request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListMCPToolsRequest {
    pub server_id: Option<String>,
}

/// List available tools response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListMCPToolsResponse {
    pub tools: Vec<MCPTool>,
    pub server_id: Option<String>,
    pub total: u32,
}