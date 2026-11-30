//! SQLite persistence types for Romduol IDE

use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use uuid::Uuid;
use chrono::{DateTime, Utc};

// ──────────────────────────── Migration version ─────────────────────────────

/// Current schema migration version
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

// ──────────────────────────── Session tables ────────────────────────────────

/// Row stored in the sessions table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SessionRow {
    pub id: Uuid,
    pub name: String,
    pub mode: String, // "IDE" | "AGENT"
    pub state: String, // session state string
    pub provider_id: String,
    pub model_id: String,
    pub context_max_tokens: Option<i64>,
    pub settings: serde_json::Value,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

/// Row stored in the messages table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MessageRow {
    pub id: Uuid,
    pub session_id: Uuid,
    pub role: String,           // "USER" | "ASSISTANT" | "SYSTEM" | "TOOL"
    pub content: serde_json::Value,
    pub branch_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub model: Option<String>,
    pub token_count: Option<i64>,
    pub duration_ms: Option<i64>,
    pub created_at: DateTime<Utc>,
}

/// Row stored in the branches table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct BranchRow {
    pub id: Uuid,
    pub session_id: Uuid,
    pub name: String,
    pub parent_branch_id: Option<Uuid>,
    pub base_message_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

/// Row stored in the tool_calls table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ToolCallRow {
    pub id: Uuid,
    pub message_id: Uuid,
    pub call_id: String,
    pub tool_name: String,
    pub arguments: serde_json::Value,
    pub result: serde_json::Value,
    pub success: bool,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Row stored in the attached_files table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AttachedFileRow {
    pub id: Uuid,
    pub session_id: Uuid,
    pub path: String,
    pub content_hash: Option<String>,
    pub language_id: Option<String>,
    pub added_at: DateTime<Utc>,
}

// ──────────────────────────── Memory table ──────────────────────────────────

/// Row stored in the memories table (long-term conversation memory)
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MemoryEntry {
    pub id: Uuid,
    pub session_id: Uuid,
    pub category: String,        // "fact" | "preference" | "reminder" | "context"
    pub title: String,
    pub content: String,
    pub relevance_score: f32,    // 0.0–1.0 for retrieval ranking
    pub created_at: DateTime<Utc>,
    pub last_accessed: DateTime<Utc>,
    pub access_count: u32,
    pub expires_at: Option<DateTime<Utc>>,
}

// ──────────────────────────── Provider / Model tables ───────────────────────

/// Row stored in the providers table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ProviderRow {
    pub id: String,
    pub name: String,
    pub api_key_encrypted: Option<String>,
    pub base_url: Option<String>,
    pub config_json: serde_json::Value,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Row stored in the models table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ModelRow {
    pub id: String,
    pub provider_id: String,
    pub name: String,
    pub max_context_tokens: i64,
    pub supports_streaming: bool,
    pub supports_tools: bool,
    pub supports_vision: bool,
    pub supports_reasoning: bool,
    pub pricing_input_per_million: Option<f64>,
    pub pricing_output_per_million: Option<f64>,
    pub cached: bool,             // registered by Romduol vs fetched live
    pub created_at: DateTime<Utc>,
}

// ──────────────────────────── MCP tables ────────────────────────────────────

/// Row stored in the mcp_servers table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MCPServerRow {
    pub id: String,
    pub name: String,
    pub transport_type: String, // "stdio" | "sse" | "websocket"
    pub transport_config: serde_json::Value,
    pub enabled: bool,
    pub timeout_ms: i64,
    pub max_retries: i64,
    pub sandbox_json: serde_json::Value,
    pub connected: bool,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Row stored in the mcp_tools table (indexed tools per server)
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MCPTraitRow {
    pub id: Uuid,
    pub server_id: String,
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

// ──────────────────────────── Skills tables ─────────────────────────────────

/// Row stored in the skills table
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SkillRow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub manifest_json: serde_json::Value,
    pub source_path: String,      // absolute path to the SKILL.md
    pub version: String,
    pub category: String,
    pub enabled: bool,
    pub installed_at: DateTime<Utc>,
}

// ──────────────────────────── Activity / usage table ────────────────────────

/// Row stored in the activity_log table (usage stats, telemetry-opt-in only)
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ActivityLogRow {
    pub id: Uuid,
    pub session_id: Uuid,
    pub event_type: String, // "message_sent" | "tool_called" | "model_switched" | "cost_incurred"
    pub event_data: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

/// Configuration row for application-level settings
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AppSettingsRow {
    pub key: String,
    pub value: serde_json::Value,
    pub updated_at: DateTime<Utc>,
}

// ──────────────────────────── SQL statement constants ───────────────────────

/// Schema migration version table name
pub const MIGRATIONS_TABLE: &str = "schema_migrations";

/// All table names
pub mod tables {
    pub const SESSIONS: &str = "sessions";
    pub const MESSAGES: &str = "messages";
    pub const BRANCHES: &str = "branches";
    pub const TOOL_CALLS: &str = "tool_calls";
    pub const ATTACHED_FILES: &str = "attached_files";
    pub const MEMORIES: &str = "memories";
    pub const PROVIDERS: &str = "providers";
    pub const MODELS: &str = "models";
    pub const MCP_SERVERS: &str = "mcp_servers";
    pub const MCP_TOOLS: &str = "mcp_tools";
    pub const SKILLS: &str = "skills";
    pub const ACTIVITY_LOG: &str = "activity_log";
    pub const APP_SETTINGS: &str = "app_settings";
}

/// Column identifiers per table
pub mod columns {
    pub mod sessions {
        pub const ID: &str = "id";
        pub const NAME: &str = "name";
        pub const MODE: &str = "mode";
        pub const STATE: &str = "state";
        pub const PROVIDER_ID: &str = "provider_id";
        pub const MODEL_ID: &str = "model_id";
        pub const CONTEXT_MAX_TOKENS: &str = "context_max_tokens";
        pub const SETTINGS: &str = "settings";
        pub const METADATA: &str = "metadata";
        pub const CREATED_AT: &str = "created_at";
        pub const UPDATED_AT: &str = "updated_at";
        pub const DELETED_AT: &str = "deleted_at";
    }
    pub mod messages {
        pub const ID: &str = "id";
        pub const SESSION_ID: &str = "session_id";
        pub const ROLE: &str = "role";
        pub const CONTENT: &str = "content";
        pub const BRANCH_ID: &str = "branch_id";
        pub const PARENT_ID: &str = "parent_id";
        pub const MODEL: &str = "model";
        pub const TOKEN_COUNT: &str = "token_count";
        pub const DURATION_MS: &str = "duration_ms";
        pub const CREATED_AT: &str = "created_at";
    }
    pub mod branches {
        pub const ID: &str = "id";
        pub const SESSION_ID: &str = "session_id";
        pub const NAME: &str = "name";
        pub const PARENT_BRANCH_ID: &str = "parent_branch_id";
        pub const BASE_MESSAGE_ID: &str = "base_message_id";
        pub const CREATED_AT: &str = "created_at";
    }
    pub mod memories {
        pub const ID: &str = "id";
        pub const SESSION_ID: &str = "session_id";
        pub const CATEGORY: &str = "category";
        pub const TITLE: &str = "title";
        pub const CONTENT: &str = "content";
        pub const RELEVANCE_SCORE: &str = "relevance_score";
        pub const CREATED_AT: &str = "created_at";
        pub const LAST_ACCESSED: &str = "last_accessed";
        pub const ACCESS_COUNT: &str = "access_count";
        pub const EXPIRES_AT: &str = "expires_at";
    }
}