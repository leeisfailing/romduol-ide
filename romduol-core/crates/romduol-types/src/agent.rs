//! Agent session and message types

use crate::store::MemoryEntry;
use crate::skills::SkillRef;
use crate::mcp::MCPServerRef;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use std::collections::HashMap;

/// Session mode - IDE or Agent
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum SessionMode {
    IDE,
    Agent,
}

/// Role of a message in conversation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum MessageRole {
    User,
    Assistant,
    System,
    Tool,
}

/// Session state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum SessionState {
    Created,
    Loading,
    Ready,
    Busy,
    Done,
    Error,
}

/// Content of a message
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "PascalCase")]
pub enum MessageContent {
    Text { text: String },
    ToolCall { call: ToolCall },
    ToolResult { result: ToolResult },
    Diff { diff: DiffContent },
}

/// Tool call from assistant
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

/// Tool execution result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub success: bool,
    pub output: serde_json::Value,
    pub error: Option<String>,
}

/// Diff content for inline edits
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffContent {
    pub file_path: String,
    pub original: String,
    pub modified: String,
    pub language: Option<String>,
}

/// Message metadata
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MessageMetadata {
    pub model: Option<String>,
    pub provider: Option<String>,
    pub token_count: Option<u32>,
    pub duration_ms: Option<u64>,
    pub extra: HashMap<String, serde_json::Value>,
}

/// A single message in conversation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: Uuid,
    pub role: MessageRole,
    pub content: MessageContent,
    pub timestamp: DateTime<Utc>,
    pub branch_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub metadata: MessageMetadata,
}

/// Session branch for conversation forking
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionBranch {
    pub id: Uuid,
    pub name: String,
    pub parent_branch_id: Option<Uuid>,
    pub base_message_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

/// Attached file reference
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachedFile {
    pub id: Uuid,
    pub path: String,
    pub content_hash: Option<String>,
    pub language_id: Option<String>,
    pub added_at: DateTime<Utc>,
}

/// Session settings
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionSettings {
    pub auto_save: bool,
    pub max_context_tokens: Option<usize>,
    pub temperature: Option<f32>,
    pub extra: HashMap<String, serde_json::Value>,
}

/// Context window section
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "PascalCase")]
pub enum ContextSection {
    SystemPrompt {
        tokens: usize,
        priority: u8,
        content: String,
    },
    UserMessage {
        tokens: usize,
        priority: u8,
        message: Message,
    },
    ToolResult {
        tokens: usize,
        priority: u8,
        result: ToolResult,
    },
    AttachedFile {
        tokens: usize,
        priority: u8,
        file: AttachedFile,
    },
    SkillContext {
        tokens: usize,
        priority: u8,
        skill: SkillRef,
    },
    Memory {
        tokens: usize,
        priority: u8,
        memory: MemoryEntry,
    },
}

impl ContextSection {
    pub fn tokens(&self) -> usize {
        match self {
            Self::SystemPrompt { tokens, .. } => *tokens,
            Self::UserMessage { tokens, .. } => *tokens,
            Self::ToolResult { tokens, .. } => *tokens,
            Self::AttachedFile { tokens, .. } => *tokens,
            Self::SkillContext { tokens, .. } => *tokens,
            Self::Memory { tokens, .. } => *tokens,
        }
    }

    pub fn priority(&self) -> u8 {
        match self {
            Self::SystemPrompt { priority, .. } => *priority,
            Self::UserMessage { priority, .. } => *priority,
            Self::ToolResult { priority, .. } => *priority,
            Self::AttachedFile { priority, .. } => *priority,
            Self::SkillContext { priority, .. } => *priority,
            Self::Memory { priority, .. } => *priority,
        }
    }

    pub fn can_summarize(&self) -> bool {
        matches!(self, Self::UserMessage { .. } | Self::ToolResult { .. } | Self::Memory { .. })
    }
}

/// Context window configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextWindow {
    pub max_tokens: usize,
    pub reserved_tokens: usize,
    pub strategy: ContextStrategy,
    pub sections: Vec<ContextSection>,
}

/// Context window strategy
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ContextStrategy {
    Sliding,
    Summarize,
    Priority,
}

/// LLM Provider configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub provider_type: String,
    pub api_key: Option<String>, // Stored encrypted
    pub base_url: Option<String>,
    pub load_balance_strategy: LoadBalanceStrategy,
    pub retry: RetryConfig,
    pub rate_limit: Option<RateLimitConfig>,
    pub extra: HashMap<String, serde_json::Value>,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            provider_type: String::new(),
            api_key: None,
            base_url: None,
            load_balance_strategy: LoadBalanceStrategy::None,
            retry: RetryConfig::default(),
            rate_limit: None,
            extra: HashMap::new(),
        }
    }
}

/// Load balancing strategy for provider selection
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum LoadBalanceStrategy {
    None,
    RoundRobin,
    LeastLatency,
    Random,
}

impl Default for LoadBalanceStrategy {
    fn default() -> Self {
        LoadBalanceStrategy::None
    }
}

/// Retry configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryConfig {
    pub max_retries: Option<u32>,
    pub base_delay_ms: Option<u64>,
    pub max_delay_ms: Option<u64>,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: Some(3),
            base_delay_ms: Some(1000),
            max_delay_ms: Some(30000),
        }
    }
}

/// Rate limit configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitConfig {
    pub requests_per_minute: u32,
    pub tokens_per_minute: u32,
}

/// Model descriptor
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDescriptor {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub max_context_tokens: usize,
    pub supports_streaming: bool,
    pub supports_tools: bool,
    pub supports_vision: bool,
    pub supports_reasoning: bool,
    pub pricing: Option<ModelPricing>,
}

/// Model pricing info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPricing {
    pub input_per_million: f64,
    pub output_per_million: f64,
}

/// Complete agent session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSession {
    pub id: Uuid,
    pub name: String,
    pub mode: SessionMode,
    pub state: SessionState,
    pub provider: ProviderConfig,
    pub model: ModelDescriptor,
    pub context_window: ContextWindow,
    pub history: Vec<Message>,
    pub branches: Vec<SessionBranch>,
    pub active_branch: Uuid,
    pub attached_files: Vec<AttachedFile>,
    pub active_skills: Vec<SkillRef>,
    pub mcp_servers: Vec<MCPServerRef>,
    pub settings: SessionSettings,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub metadata: HashMap<String, serde_json::Value>,
}

/// Request to create a new session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSessionParams {
    pub name: Option<String>,
    pub mode: SessionMode,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub initial_context: Option<Vec<ContextSection>>,
}

/// Request to send a message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendMessageParams {
    pub session_id: Uuid,
    pub message: ChatMessage,
    pub branch_id: Option<Uuid>,
}

/// Chat message for API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
    pub attachments: Vec<AttachedFile>,
}

/// Streaming chat chunk
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "PascalCase")]
pub enum ChatChunk {
    Text { delta: String },
    ToolCall { call: ToolCall },
    ToolResult { result: ToolResult },
    Done { session_id: Uuid, message_id: Uuid },
    Error { message: String },
}

/// Tool call request from workbench
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRequest {
    pub session_id: Uuid,
    pub call: ToolCall,
}

/// Session list response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionListItem {
    pub id: Uuid,
    pub name: String,
    pub mode: SessionMode,
    pub state: SessionState,
    pub model: String,
    pub updated_at: DateTime<Utc>,
    pub message_count: usize,
}