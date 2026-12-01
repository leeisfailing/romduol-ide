use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use thiserror::Error;

// ─── Errors ─────────────────────────────────────────────────────────────────

#[derive(Error, Debug)]
pub enum RomduolError {
    #[error("IPC error: {0}")]
    Ipc(IpcError),

    #[error("Store error: {0}")]
    Store(StoreError),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Provider error: {0}")]
    Provider(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("SQL error: {0}")]
    Sql(#[from] sqlx::Error),

    #[error("MCP error: {0}")]
    Mcp(String),
}

#[derive(Debug)]
pub struct IpcError {
    pub kind: IpcErrorKind,
    pub source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcErrorKind {
    ConnectionFailed,
    SerializationFailed,
    DeserializationFailed,
    MethodNotFound,
    InvalidParams,
    InternalError,
    Timeout,
    ChannelClosed,
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if let Some(src) = &self.source {
            write!(f, ": {}", src)?;
        }
        Ok(())
    }
}

impl std::error::Error for IpcError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_ref().map(|e| e.as_ref() as &(dyn std::error::Error + 'static))
    }
}

impl From<std::io::Error> for IpcError {
    fn from(e: std::io::Error) -> Self {
        Self {
            kind: IpcErrorKind::ConnectionFailed,
            source: Some(Box::new(e)),
        }
    }
}

impl From<serde_json::Error> for IpcError {
    fn from(e: serde_json::Error) -> Self {
        Self {
            kind: IpcErrorKind::SerializationFailed,
            source: Some(Box::new(e)),
        }
    }
}

#[derive(Debug)]
pub struct StoreError {
    pub kind: StoreErrorKind,
    pub source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreErrorKind {
    ConnectionFailed,
    MigrationFailed,
    QueryFailed,
    NotFound,
    ConstraintViolation,
    SerializationFailed,
    InvalidData,
    BackupFailed,
    EncryptionFailed,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if let Some(src) = &self.source {
            write!(f, ": {}", src)?;
        }
        Ok(())
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_ref().map(|e| e.as_ref() as &(dyn std::error::Error + 'static))
    }
}

impl From<sqlx::Error> for StoreError {
    fn from(e: sqlx::Error) -> Self {
        let kind = match &e {
            sqlx::Error::Database(_) => StoreErrorKind::QueryFailed,
            sqlx::Error::Migrate(_) => StoreErrorKind::MigrationFailed,
            sqlx::Error::PoolClosed => StoreErrorKind::ConnectionFailed,
            sqlx::Error::RowNotFound => StoreErrorKind::NotFound,
            sqlx::Error::ColumnNotFound(_) => StoreErrorKind::InvalidData,
            sqlx::Error::Decode(_) => StoreErrorKind::InvalidData,
            sqlx::Error::Encode(_) => StoreErrorKind::InvalidData,
            _ => StoreErrorKind::QueryFailed,
        };
        Self {
            kind,
            source: Some(Box::new(e)),
        }
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        Self {
            kind: StoreErrorKind::SerializationFailed,
            source: Some(Box::new(e)),
        }
    }
}

impl StoreError {
    /// Create a new StoreError with the given kind and message
    pub fn new(kind: StoreErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            source: Some(Box::new(std::io::Error::other(message.into()))),
        }
    }
}

/// Result type for Romduol operations
pub type RomduolResult<T = ()> = Result<T, RomduolError>;

impl RomduolError {
    /// Return a JSON-RPC-compatible error representation.
    pub fn as_json_rpc_error(&self) -> JsonRpcError {
        match self {
            RomduolError::Ipc(e) => JsonRpcError::new(-32001, e.to_string(), None),
            RomduolError::Store(e) => JsonRpcError::new(-32002, e.to_string(), None),
            RomduolError::Serialization(e) => JsonRpcError::new(-32700, e.to_string(), None),
            RomduolError::Provider(msg) => JsonRpcError::new(-32003, msg.clone(), None),
            RomduolError::Io(e) => JsonRpcError::new(-32004, e.to_string(), None),
            RomduolError::Sql(e) => JsonRpcError::new(-32005, e.to_string(), None),
            RomduolError::Mcp(msg) => JsonRpcError::new(-32006, msg.clone(), None),
        }
    }
}

// Serialize RomduolError as a JSON-RPC error object so it can appear in responses.
impl Serialize for RomduolError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let err = self.as_json_rpc_error();
        err.serialize(serializer)
    }
}

// Deserialize is intentionally not derived — RomduolError represents failures,
// not data that comes from external JSON. A manual impl is provided only because
// some code paths need `From<String>`-style deserialization stubs.
impl<'de> Deserialize<'de> for RomduolError {
    fn deserialize<D>(_deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de;
        Err(de::Error::custom(
            "RomduolError cannot be deserialized from JSON",
        ))
    }
}

// ─── JSON-RPC Types ──────────────────────────────────────────────────────────

/// JSON-RPC 2.0 request ID - using u64 for memory efficiency (4-8 bytes vs String allocation)
/// JSON-RPC spec allows numbers, strings, or null for IDs. We use u64 for performance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JsonRpcId(pub u64);

impl JsonRpcId {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        Self(COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for JsonRpcId {
    fn default() -> Self {
        Self::new()
    }
}

impl From<u64> for JsonRpcId {
    fn from(v: u64) -> Self {
        Self(v)
    }
}

impl From<JsonRpcId> for u64 {
    fn from(v: JsonRpcId) -> Self {
        v.0
    }
}

impl std::fmt::Display for JsonRpcId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Custom deserializer for JsonRpcId to handle both numbers and strings (per JSON-RPC spec)
mod jsonrpc_id_serde {
    use super::JsonRpcId;
    use serde::{de, Deserialize, Deserializer};

    pub fn deserialize<'de, D>(deserializer: D) -> Result<JsonRpcId, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct IdVisitor;
        impl<'de> de::Visitor<'de> for IdVisitor {
            type Value = JsonRpcId;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON-RPC id (number or string)")
            }

            fn visit_u64<E>(self, v: u64) -> Result<JsonRpcId, E>
            where
                E: de::Error,
            {
                Ok(JsonRpcId(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<JsonRpcId, E>
            where
                E: de::Error,
            {
                if v >= 0 {
                    Ok(JsonRpcId(v as u64))
                } else {
                    Err(de::Error::custom("negative JSON-RPC id"))
                }
            }

            fn visit_str<E>(self, v: &str) -> Result<JsonRpcId, E>
            where
                E: de::Error,
            {
                v.parse::<u64>().map(JsonRpcId).map_err(de::Error::custom)
            }
        }
        deserializer.deserialize_any(IdVisitor)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    #[serde(deserialize_with = "jsonrpc_id_serde::deserialize")]
    pub id: JsonRpcId,
    pub method: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    #[serde(deserialize_with = "jsonrpc_id_serde::deserialize")]
    pub id: JsonRpcId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl JsonRpcError {
    pub fn new(code: i32, message: impl Into<String>, data: Option<serde_json::Value>) -> Self {
        Self {
            code,
            message: message.into(),
            data,
        }
    }
}

impl std::fmt::Display for JsonRpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "JSON-RPC error {}: {}", self.code, self.message)
    }
}

impl std::error::Error for JsonRpcError {}

// ─── Domain Types ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AgentSessionId(pub String);

impl std::fmt::Display for AgentSessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Anthropic,
    OpenAI,
    Google,
    Ollama,
    OpenRouter,
    Custom,
}

impl std::fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProviderKind::Anthropic => write!(f, "anthropic"),
            ProviderKind::OpenAI => write!(f, "openai"),
            ProviderKind::Google => write!(f, "google"),
            ProviderKind::Ollama => write!(f, "ollama"),
            ProviderKind::OpenRouter => write!(f, "openrouter"),
            ProviderKind::Custom => write!(f, "custom"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LLMModel {
    pub id: String,
    pub name: String,
    pub provider: ProviderKind,
    #[serde(rename = "maxContextTokens")]
    pub max_context_tokens: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    System,
    User,
    Assistant,
    Tool,
}

impl std::fmt::Display for MessageRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MessageRole::System => write!(f, "system"),
            MessageRole::User => write!(f, "user"),
            MessageRole::Assistant => write!(f, "assistant"),
            MessageRole::Tool => write!(f, "tool"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Created,
    Loading,
    Ready,
    Busy,
    Done,
    Error,
}

impl std::fmt::Display for SessionState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionState::Created => write!(f, "created"),
            SessionState::Loading => write!(f, "loading"),
            SessionState::Ready => write!(f, "ready"),
            SessionState::Busy => write!(f, "busy"),
            SessionState::Done => write!(f, "done"),
            SessionState::Error => write!(f, "error"),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillManifest {
    pub name: String,
    pub description: String,
    pub version: String,
    #[serde(rename = "category")]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

pub mod store;
pub mod agent;
pub mod skills;
pub mod mcp;
pub mod llm;
