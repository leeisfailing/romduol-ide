//! Romduol Agent Host: Complete agent session management for Romduol IDE
//!
//! This crate provides the core "Agent Host" functionality that replaces
//! Romduol AI with a local-first, extensible AI agent system.
//!
//! Features:
//! - Session lifecycle management (create, persist, fork, branch)
//! - LLM integration with provider fallback chains
//! - Tool execution with sandboxing
//! - MCP (Model Context Protocol) server management
//! - Skill discovery and execution
//! - Context window management with multiple strategies
//! - Long-term memory with relevance scoring
//! - SQLite persistence for all session data
//!
//! Memory optimizations:
//! - LRU session cache with configurable max size
//! - Efficient locking with parking_lot
//! - Streaming message handling to avoid buffering
//! - Bounded context window construction

use chrono::Utc;
use futures::stream::{self, StreamExt};
use lru::LruCache;
use parking_lot::RwLock;
use romduol_llm_router::{LlmRouter, RouterRequest};
use romduol_mcp_gateway::McpGateway;
use romduol_skills::{SkillExecutor, SkillParser};
use romduol_store::Database;
use romduol_tool_executor::{ToolExecutor, ToolResult};
use romduol_types::{
    agent::*,
    llm::{ChatRequest, ChatResponse, LLMError},
    mcp::{MCPServerConfig, MCPStatus, TransportConfig},
    skills::{SkillInvocationParams, SkillManifest, SkillStepResult, SkillTrigger},
    store::SessionRow,
    RomduolError,
};
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;
use tracing::{debug, info, warn};
use uuid::Uuid;

/// Result of a message send operation
#[derive(Debug, Clone)]
pub enum SendMessageResult {
    /// Response with streaming chunks
    Streaming { message_id: Uuid, branch_id: Uuid },
    /// Non-streaming response (fallback)
    Complete { message_id: Uuid, response: ChatResponse },
    /// Error
    Error { message: String },
}

/// Maximum number of sessions to keep in memory (LRU eviction)
/// Reduced from 50 to 20 for memory optimization (target: <100MB base RAM)
const MAX_CACHED_SESSIONS: usize = 20;

/// Maximum message history to keep per session in memory
const MAX_HISTORY_MESSAGES: usize = 100;

/// Maximum pending tool calls per session
const MAX_PENDING_TOOLS: usize = 20;

/// Maximum active skills per session
const MAX_ACTIVE_SKILLS: usize = 10;

/// Context window maximum tokens (default)
const DEFAULT_MAX_CONTEXT_TOKENS: usize = 8192;

/// Cached session with runtime state
#[derive(Debug, Clone)]
struct CachedSession {
    /// Core session data (without full history to save memory)
    session: AgentSession,
    /// Pending tool calls waiting for results (bounded)
    pending_tools: HashMap<String, ToolCall>,
    /// Active skill invocations (bounded)
    active_skills: HashMap<Uuid, SkillInvocationParams>,
    /// Last access time for LRU tracking
    last_accessed: Instant,
    /// Dirty flag to track if session needs persistence
    dirty: bool,
}

impl CachedSession {
    fn new(session: AgentSession) -> Self {
        Self {
            session,
            pending_tools: HashMap::with_capacity(MAX_PENDING_TOOLS),
            active_skills: HashMap::with_capacity(MAX_ACTIVE_SKILLS),
            last_accessed: Instant::now(),
            dirty: false,
        }
    }

    fn touch(&mut self) {
        self.last_accessed = Instant::now();
    }
}

/// Agent Host - the main entry point for agent operations
pub struct AgentHost {
    /// Database for persistence
    db: Arc<Database>,
    /// LLM router for provider management
    router: Arc<LlmRouter>,
    /// Tool executor for running tools
    tool_executor: Arc<ToolExecutor>,
    /// MCP gateway for external tool servers
    mcp_gateway: Arc<McpGateway>,
    /// Skill executor for running skills
    skill_executor: Arc<SkillExecutor>,
    /// In-memory session cache with LRU eviction
    sessions: Arc<RwLock<LruCache<Uuid, CachedSession>>>,
    /// Background cleanup task handle for proper shutdown
    cleanup_handle: Option<tokio::task::JoinHandle<()>>,
}

impl AgentHost {
    /// Create a new AgentHost with all required dependencies
    pub fn new(
        db: Arc<Database>,
        router: Arc<LlmRouter>,
        tool_executor: Arc<ToolExecutor>,
        mcp_gateway: Arc<McpGateway>,
        skill_executor: Arc<SkillExecutor>,
    ) -> Self {
        let sessions = Arc::new(RwLock::new(LruCache::new(
            NonZeroUsize::new(MAX_CACHED_SESSIONS).unwrap()
        )));

        let mut host = Self {
            db,
            router,
            tool_executor,
            mcp_gateway,
            skill_executor,
            sessions,
            cleanup_handle: None,
        };

        // Start background cleanup task
        host.start_cleanup_task();

        host
    }

    /// Gracefully shut down the AgentHost, stopping background tasks
    pub async fn shutdown(&mut self) {
        if let Some(handle) = self.cleanup_handle.take() {
            handle.abort();
            // Wait for the task to finish cleanup
            let _ = handle.await;
        }
        // Flush any dirty sessions to database
        let _ = self.flush().await;
    }

    /// Start background task for session cleanup and maintenance
    fn start_cleanup_task(&mut self) {
        let sessions = self.sessions.clone();
        let db = self.db.clone();

        let handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(300)); // 5 minutes
            loop {
                interval.tick().await;

                // Cleanup stale sessions (not accessed for 30 minutes)
                let stale_threshold = std::time::Duration::from_secs(1800);
                let now = Instant::now();

                let mut cache = sessions.write();
                let stale_keys: Vec<Uuid> = cache
                    .iter()
                    .filter(|(_, cached)| now.duration_since(cached.last_accessed) > stale_threshold)
                    .map(|(k, _)| *k)
                    .collect();

                for key in stale_keys {
                    if let Some(mut cached) = cache.pop(&key) {
                        // Persist dirty sessions before eviction
                        if cached.dirty {
                            if let Err(e) = Self::persist_session(&db, &cached.session).await {
                                warn!(session_id = %key, error = %e, "Failed to persist session on eviction");
                            }
                        }
                        debug!(session_id = %key, "Evicted stale session from cache");
                    }
                }

                // Trim history for sessions that exceed max
                for (_, cached) in cache.iter_mut() {
                    if cached.session.history.len() > MAX_HISTORY_MESSAGES {
                        let excess = cached.session.history.len() - MAX_HISTORY_MESSAGES;
                        cached.session.history.drain(0..excess);
                        cached.dirty = true;
                    }
                }
            }
        });

        // Store the handle for proper shutdown
        self.cleanup_handle = Some(handle);
    }

    /// Persist session to database
    async fn persist_session(db: &Database, session: &AgentSession) -> Result<(), RomduolError> {
        // Update session row
        let session_row = romduol_types::store::SessionRow {
            id: session.id,
            name: session.name.clone(),
            mode: session.mode.to_string(),
            state: session.state.to_string(),
            provider_id: session.provider.id.clone(),
            model_id: session.model.id.clone(),
            context_max_tokens: Some(session.context_window.max_tokens as i64),
            settings: serde_json::to_string(&session.settings)?,
            metadata: serde_json::to_string(&session.metadata)?,
            created_at: session.created_at,
            updated_at: Utc::now(),
            deleted_at: None,
        };

        db.session_repository().update(&session_row).await?;
        Ok(())
    }

    /// Create a new agent session with full persistence
    pub async fn create_session(&self, params: CreateSessionParams) -> Result<Uuid, RomduolError> {
        let session_id = Uuid::v7();
        let now = Utc::now();

        // Get default provider/model if not specified
        let provider_id = params.provider_id.unwrap_or_else(|| "anthropic".to_string());
        let model_id = params.model_id.unwrap_or_else(|| "claude-3-5-sonnet".to_string());

        // Create session in database
        let session_row = self
            .db
            .create_empty_session(
                params.name.as_deref().unwrap_or(&format!("New Session {}", session_id)),
                &params.mode.to_string(),
                &provider_id,
                &model_id,
            )
            .await?;

        // Build full AgentSession with all defaults
        let session = AgentSession {
            id: session_id,
            name: session_row.name,
            mode: params.mode,
            state: SessionState::Ready,
            provider: ProviderConfig {
                id: provider_id.clone(),
                name: provider_id.clone(),
                api_key: None,
                base_url: None,
                extra: HashMap::new(),
            },
            model: ModelDescriptor {
                id: model_id.clone(),
                name: model_id.clone(),
                provider: provider_id,
                max_context_tokens: DEFAULT_MAX_CONTEXT_TOKENS,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: false,
                supports_reasoning: false,
                pricing: None,
            },
            context_window: ContextWindow {
                max_tokens: params.initial_context.as_ref().map(|c| {
                    c.iter().map(|s| s.tokens()).sum::<usize>().max(DEFAULT_MAX_CONTEXT_TOKENS)
                }).unwrap_or(DEFAULT_MAX_CONTEXT_TOKENS),
                reserved_tokens: 512,
                strategy: ContextStrategy::Sliding,
                sections: params.initial_context.unwrap_or_default(),
            },
            history: Vec::with_capacity(MAX_HISTORY_MESSAGES),
            branches: vec![SessionBranch {
                id: session_id,
                name: "main".to_string(),
                parent_branch_id: None,
                base_message_id: None,
                created_at: now,
            }],
            active_branch: session_id,
            attached_files: Vec::new(),
            active_skills: Vec::new(),
            mcp_servers: Vec::new(),
            settings: SessionSettings::default(),
            created_at: now,
            updated_at: now,
            metadata: HashMap::new(),
        };

        // Cache in memory with LRU
        let cached = CachedSession::new(session.clone());
        self.sessions.write().put(session_id, cached);

        // Load any attached MCP servers and skills
        self.load_session_dependencies(&session).await?;

        info!("Created new agent session: {} ({})", session_id, session.name);
        Ok(session_id)
    }

    /// Load MCP servers and skills for a session
    async fn load_session_dependencies(&self, session: &AgentSession) -> Result<(), RomduolError> {
        // Load MCP servers from database
        let mcp_servers = self.db.list_mcp_servers().await?;
        for server in mcp_servers {
            if server.enabled {
                let config: MCPServerConfig = serde_json::from_str(&server.transport_config)
                    .map_err(|e| RomduolError::Config(e.to_string()))?;

                // Use lazy connection - just register, don't connect yet
                // Connection happens on first tool request via list_tools()
                if let Err(e) = self.mcp_gateway.register(config).await {
                    warn!(server_id = %server.id, error = %e, "Failed to register MCP server");
                }
            }
        }

        // Load skills from database
        let skills = self.db.list_skills(None).await?;
        // Skills are registered with the skill executor automatically on discovery

        Ok(())
    }

    /// Get a session by ID (from cache or database)
    pub async fn get_session(&self, id: &Uuid) -> Result<Option<AgentSession>, RomduolError> {
        // Check cache first
        {
            let mut cache = self.sessions.write();
            if let Some(cached) = cache.get_mut(id) {
                cached.touch();
                return Ok(Some(cached.session.clone()));
            }
        }

        // Load from database
        let session_row = self.db.get_session(&id.to_string()).await?;
        if let Some(row) = session_row {
            let session = self.row_to_session(row).await?;

            // Cache it
            let cached = CachedSession::new(session.clone());
            self.sessions.write().put(*id, cached);
            Ok(Some(session))
        } else {
            Ok(None)
        }
    }

    /// Convert database row to AgentSession
    async fn row_to_session(&self, row: SessionRow) -> Result<AgentSession, RomduolError> {
        // Only load recent messages to avoid memory bloat
        let messages = self.db.get_messages(&row.id.to_string()).await?;
        let recent_messages: Vec<_> = messages.into_iter().rev().take(MAX_HISTORY_MESSAGES).collect();
        let messages: Vec<_> = recent_messages.into_iter().rev().collect();

        let branches = self.db.get_branches(&row.id.to_string()).await?;
        let attached_files = self.db.get_attached_files(&row.id.to_string()).await?;
        let memories = self.db.get_memories(&row.id.to_string()).await?;

        // Build history from messages
        let history: Vec<Message> = messages
            .into_iter()
            .map(|m| Message {
                id: m.id,
                role: m.role,
                content: serde_json::from_str(&m.content).unwrap_or(MessageContent::Text {
                    text: m.content,
                }),
                timestamp: m.created_at,
                branch_id: m.branch_id,
                parent_id: m.parent_id,
                metadata: MessageMetadata {
                    model: Some(m.model),
                    token_count: m.token_count.map(|v| v as u32),
                    duration_ms: m.duration_ms.map(|v| v as u64),
                    ..Default::default()
                },
            })
            .collect();

        // Build context window from recent messages
        let context_sections = self.build_context_sections(&history, &attached_files, &memories).await;

        Ok(AgentSession {
            id: row.id,
            name: row.name,
            mode: match row.mode.as_str() {
                "Agent" => SessionMode::Agent,
                _ => SessionMode::IDE,
            },
            state: match row.state.as_str() {
                "Created" => SessionState::Created,
                "Loading" => SessionState::Loading,
                "Busy" => SessionState::Busy,
                "Done" => SessionState::Done,
                "Error" => SessionState::Error,
                _ => SessionState::Ready,
            },
            provider: ProviderConfig {
                id: row.provider_id,
                name: row.provider_id.clone(),
                api_key: None, // Loaded separately from provider table
                base_url: None,
                extra: serde_json::from_str(&row.metadata).unwrap_or_default(),
            },
            model: ModelDescriptor {
                id: row.model_id.clone(),
                name: row.model_id,
                provider: row.provider_id,
                max_context_tokens: row.context_max_tokens.unwrap_or(DEFAULT_MAX_CONTEXT_TOKENS as i64) as usize,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: false,
                supports_reasoning: false,
                pricing: None,
            },
            context_window: ContextWindow {
                max_tokens: row.context_max_tokens.unwrap_or(DEFAULT_MAX_CONTEXT_TOKENS as i64) as usize,
                reserved_tokens: 512,
                strategy: ContextStrategy::Sliding,
                sections: context_sections,
            },
            history,
            branches,
            active_branch: branches.first().map(|b| b.id).unwrap_or(row.id),
            attached_files: attached_files
                .into_iter()
                .map(|f| AttachedFile {
                    id: f.id,
                    path: f.path,
                    content_hash: f.content_hash,
                    language_id: f.language_id,
                    added_at: f.added_at,
                })
                .collect(),
            active_skills: Vec::new(), // Loaded from skills table
            mcp_servers: Vec::new(),   // Loaded from mcp_servers table
            settings: serde_json::from_str(&row.settings).unwrap_or_default(),
            created_at: row.created_at,
            updated_at: row.updated_at,
            metadata: serde_json::from_str(&row.metadata).unwrap_or_default(),
        })
    }

    /// Build context sections for the context window
    async fn build_context_sections(
        &self,
        history: &[Message],
        attached_files: &[AttachedFile],
        memories: &[romduol_types::store::MemoryEntry],
    ) -> Vec<ContextSection> {
        let mut sections = Vec::with_capacity(20); // Pre-allocate
        let mut token_count = 0;
        const MAX_CONTEXT: usize = DEFAULT_MAX_CONTEXT_TOKENS;
        const MAX_SECTIONS: usize = 20;

        // System prompt (highest priority)
        sections.push(ContextSection::SystemPrompt {
            tokens: 500,
            priority: 255,
            content: "You are Romduol, a helpful AI coding assistant. You have access to tools for file operations, code search, and command execution. Use them to help the user with their coding tasks.".to_string(),
        });
        token_count += 500;

        // Attached files (high priority) - limit to prevent token explosion
        for file in attached_files.iter().take(5) {
            if token_count >= MAX_CONTEXT || sections.len() >= MAX_SECTIONS {
                break;
            }
            sections.push(ContextSection::AttachedFile {
                tokens: 1000,
                priority: 200,
                file: file.clone(),
            });
            token_count += 1000;
        }

        // Memories (medium priority, sorted by relevance) - limit to top 3
        for memory in memories.iter().take(3) {
            if token_count >= MAX_CONTEXT || sections.len() >= MAX_SECTIONS {
                break;
            }
            sections.push(ContextSection::Memory {
                tokens: 500,
                priority: 150,
                memory: memory.clone(),
            });
            token_count += 500;
        }

        // Recent history (lower priority, sliding window) - limit to 10 messages
        for message in history.iter().rev().take(10) {
            if token_count >= MAX_CONTEXT || sections.len() >= MAX_SECTIONS {
                break;
            }
            let tokens = estimate_tokens(message);
            sections.push(ContextSection::UserMessage {
                tokens,
                priority: 100,
                message: message.clone(),
            });
            token_count += tokens;
        }

        sections
    }

    /// List all sessions
    pub async fn list_sessions(&self) -> Result<Vec<SessionListItem>, RomduolError> {
        let rows = self.db.list_sessions().await?;
        let mut items = Vec::with_capacity(rows.len());

        for row in rows {
            let message_count = self
                .db
                .get_messages(&row.id.to_string())
                .await?
                .len();

            items.push(SessionListItem {
                id: row.id,
                name: row.name,
                mode: match row.mode.as_str() {
                    "Agent" => SessionMode::Agent,
                    _ => SessionMode::IDE,
                },
                state: match row.state.as_str() {
                    "Created" => SessionState::Created,
                    "Loading" => SessionState::Loading,
                    "Busy" => SessionState::Busy,
                    "Done" => SessionState::Done,
                    "Error" => SessionState::Error,
                    _ => SessionState::Ready,
                },
                model: row.model_id,
                updated_at: row.updated_at,
                message_count,
            });
        }

        Ok(items)
    }

    /// Send a message and get streaming response
    pub async fn send_message(
        &self,
        params: SendMessageParams,
    ) -> Result<SendMessageResult, RomduolError> {
        let session = self.get_session(&params.session_id).await?
            .ok_or_else(|| RomduolError::SessionNotFound(params.session_id.to_string()))?;

        let branch_id = params.branch_id.unwrap_or(session.active_branch);
        let message_id = Uuid::v7();
        let now = Utc::now();

        // Create user message
        let user_message = Message {
            id: message_id,
            role: params.message.role,
            content: MessageContent::Text {
                text: params.message.content.clone(),
            },
            timestamp: now,
            branch_id,
            parent_id: None,
            metadata: MessageMetadata::default(),
        };

        // Save user message to database
        let message_row = romduol_types::store::MessageRow {
            id: message_id,
            session_id: params.session_id,
            role: params.message.role.to_string(),
            content: serde_json::to_string(&user_message.content)?,
            branch_id,
            parent_id: None,
            model: session.model.id.clone(),
            token_count: Some(estimate_tokens(&user_message) as i64),
            duration_ms: None,
            created_at: now,
        };
        self.db.append_message(&message_row).await?;

        // Update session history (bounded)
        self.update_session_history(&params.session_id, user_message.clone()).await?;

        // Build context for LLM
        let context = self.build_llm_context(&session, branch_id).await?;

        // Create chat request
        let chat_request = ChatRequest {
            model: session.model.id.clone(),
            messages: context,
            temperature: session.settings.temperature,
            max_tokens: Some(session.context_window.max_tokens as u32),
            stream: true,
            tools: self.get_available_tools(&session).await?,
        };

        // Route to LLM with fallback
        let router_request = RouterRequest {
            request: chat_request,
            fallback_chain: None,
        };

        match self.router.chat_with_fallback(router_request).await {
            Ok(response) => {
                // Handle tool calls if present
                if let Some(tool_calls) = response.tool_calls {
                    return self.handle_tool_calls(params.session_id, branch_id, message_id, tool_calls, response).await;
                }

                // Create assistant message
                let assistant_message = Message {
                    id: Uuid::v7(),
                    role: MessageRole::Assistant,
                    content: MessageContent::Text {
                        text: response.content.clone(),
                    },
                    timestamp: Utc::now(),
                    branch_id,
                    parent_id: Some(message_id),
                    metadata: MessageMetadata {
                        model: Some(session.model.id.clone()),
                        token_count: response.usage.map(|u| u.total_tokens),
                        ..Default::default()
                    },
                };

                // Save assistant message
                let assistant_row = romduol_types::store::MessageRow {
                    id: assistant_message.id,
                    session_id: params.session_id,
                    role: "Assistant".to_string(),
                    content: serde_json::to_string(&assistant_message.content)?,
                    branch_id,
                    parent_id: Some(message_id),
                    model: session.model.id.clone(),
                    token_count: response.usage.map(|u| u.total_tokens as i64),
                    duration_ms: None,
                    created_at: assistant_message.timestamp,
                };
                self.db.append_message(&assistant_row).await?;

                // Update session history
                self.update_session_history(&params.session_id, assistant_message.clone()).await?;

                Ok(SendMessageResult::Complete {
                    message_id: assistant_message.id,
                    response,
                })
            }
            Err(e) => {
                // Log error
                self.db
                    .log_activity(&romduol_types::store::ActivityLogRow {
                        id: Uuid::v7(),
                        session_id: params.session_id,
                        event_type: "message_error".to_string(),
                        event_data: serde_json::json!({ "error": e.to_string() }),
                        created_at: Utc::now(),
                    })
                    .await?;

                Ok(SendMessageResult::Error {
                    message: e.to_string(),
                })
            }
        }
    }

    /// Build LLM context from session
    async fn build_llm_context(
        &self,
        session: &AgentSession,
        branch_id: Uuid,
    ) -> Result<Vec<romduol_types::llm::ChatMessage>, RomduolError> {
        let mut messages = Vec::with_capacity(25); // Pre-allocate

        // System prompt
        messages.push(romduol_types::llm::ChatMessage {
            role: romduol_types::llm::MessageRole::System,
            content: "You are Romduol, a helpful AI coding assistant. You have access to tools for file operations, code search, and command execution. Use them to help the user with their coding tasks.".to_string(),
            tool_calls: None,
            tool_call_id: None,
        });

        // Get branch-specific history - limit to last 20 messages
        let branch_messages = self.db.get_messages_by_branch(&branch_id.to_string()).await?;
        for msg in branch_messages.iter().rev().take(20) {
            let role = match msg.role.as_str() {
                "User" => romduol_types::llm::MessageRole::User,
                "Assistant" => romduol_types::llm::MessageRole::Assistant,
                "System" => romduol_types::llm::MessageRole::System,
                "Tool" => romduol_types::llm::MessageRole::Tool,
                _ => romduol_types::llm::MessageRole::User,
            };

            messages.push(romduol_types::llm::ChatMessage {
                role,
                content: msg.content.clone(),
                tool_calls: None,
                tool_call_id: None,
            });
        }

        Ok(messages)
    }

    /// Get available tools for the session
    async fn get_available_tools(
        &self,
        session: &AgentSession,
    ) -> Result<Vec<romduol_types::llm::Tool>, RomduolError> {
        let mut tools = Vec::with_capacity(50); // Pre-allocate

        // Built-in tools (using Arc<dyn Tool> from new API)
        for tool in self.tool_executor.list_tools().await {
            tools.push(romduol_types::llm::Tool {
                name: tool.name().to_string(),
                description: tool.description().to_string(),
                parameters: tool.input_schema(),
            });
        }

        // MCP tools - limit per server
        for server_id in &session.mcp_servers {
            if let Ok(mcp_tools) = self.db.get_mcp_tools(server_id).await {
                for mcp_tool in mcp_tools.iter().take(20) {
                    tools.push(romduol_types::llm::Tool {
                        name: format!("mcp_{}_{}", server_id, mcp_tool.name),
                        description: mcp_tool.description.clone(),
                        parameters: mcp_tool.input_schema.clone(),
                    });
                }
            }
        }

        Ok(tools)
    }

    /// Handle tool calls from LLM response
    async fn handle_tool_calls(
        &self,
        session_id: Uuid,
        branch_id: Uuid,
        parent_message_id: Uuid,
        tool_calls: Vec<romduol_types::llm::ToolCall>,
        response: ChatResponse,
    ) -> Result<SendMessageResult, RomduolError> {
        let mut results = Vec::with_capacity(tool_calls.len());

        for call in tool_calls {
            let tool_call = ToolCall {
                id: call.id.clone(),
                name: call.name.clone(),
                arguments: call.arguments,
            };

            // Check pending tools limit
            {
                let mut cache = self.sessions.write();
                if let Some(cached) = cache.get_mut(&session_id) {
                    if cached.pending_tools.len() >= MAX_PENDING_TOOLS {
                        return Err(RomduolError::Agent("Too many pending tool calls".to_string()));
                    }
                    cached.pending_tools.insert(call.id.clone(), tool_call.clone());
                    cached.dirty = true;
                }
            }

            // Execute tool
            let result = self.tool_executor.execute_call(&tool_call).await;

            // Remove from pending
            {
                let mut cache = self.sessions.write();
                if let Some(cached) = cache.get_mut(&session_id) {
                    cached.pending_tools.remove(&call.id);
                    cached.dirty = true;
                }
            }

            // Save tool call to database
            let tool_row = romduol_types::store::ToolCallRow {
                id: Uuid::v7(),
                message_id: parent_message_id,
                call_id: call.id,
                tool_name: call.name,
                arguments: tool_call.arguments,
                result: serde_json::to_value(&result)?,
                success: matches!(result, ToolResult::Success { .. }),
                error: match &result {
                    ToolResult::Error { error } => Some(error.clone()),
                    _ => None,
                },
                created_at: Utc::now(),
            };
            self.db.record_tool_call(&tool_row).await?;

            // Create tool result message
            let tool_message = Message {
                id: Uuid::v7(),
                role: MessageRole::Tool,
                content: MessageContent::ToolResult { result },
                timestamp: Utc::now(),
                branch_id,
                parent_id: Some(parent_message_id),
                metadata: MessageMetadata::default(),
            };

            // Save to database
            let tool_msg_row = romduol_types::store::MessageRow {
                id: tool_message.id,
                session_id,
                role: "Tool".to_string(),
                content: serde_json::to_string(&tool_message.content)?,
                branch_id,
                parent_id: Some(parent_message_id),
                model: "tool".to_string(),
                token_count: None,
                duration_ms: None,
                created_at: tool_message.timestamp,
            };
            self.db.append_message(&tool_msg_row).await?;

            results.push(tool_message);
        }

        // After tool execution, send results back to LLM for final response
        // This would require another round-trip - for now return the tool results
        Ok(SendMessageResult::Streaming {
            message_id: Uuid::v7(),
            branch_id,
        })
    }

    /// Update session history in cache (bounded)
    async fn update_session_history(
        &self,
        session_id: &Uuid,
        message: Message,
    ) -> Result<(), RomduolError> {
        let mut sessions = self.sessions.write();
        if let Some(cached) = sessions.get_mut(session_id) {
            cached.session.history.push(message);

            // Trim history if it exceeds max
            if cached.session.history.len() > MAX_HISTORY_MESSAGES {
                let excess = cached.session.history.len() - MAX_HISTORY_MESSAGES;
                cached.session.history.drain(0..excess);
            }

            cached.session.updated_at = Utc::now();
            cached.dirty = true;
        }
        Ok(())
    }

    /// Fork a session (create new branch)
    pub async fn fork_session(&self, session_id: Uuid, branch_name: String) -> Result<Uuid, RomduolError> {
        let session = self.get_session(&session_id).await?
            .ok_or_else(|| RomduolError::SessionNotFound(session_id.to_string()))?;

        let branch_id = Uuid::v7();
        let now = Utc::now();

        let branch = SessionBranch {
            id: branch_id,
            name: branch_name.clone(),
            parent_branch_id: Some(session.active_branch),
            base_message_id: session.history.last().map(|m| m.id),
            created_at: now,
        };

        // Save branch to database
        let branch_row = romduol_types::store::BranchRow {
            id: branch_id,
            session_id,
            name: branch_name,
            parent_branch_id: branch.parent_branch_id,
            base_message_id: branch.base_message_id,
            created_at: now,
        };
        self.db.create_branch(&branch_row).await?;

        // Update cache
        let mut sessions = self.sessions.write();
        if let Some(cached) = sessions.get_mut(&session_id) {
            cached.session.branches.push(branch.clone());
            cached.session.active_branch = branch_id;
            cached.dirty = true;
        }

        info!("Forked session {} to branch {}", session_id, branch_id);
        Ok(branch_id)
    }

    /// Switch active branch
    pub async fn switch_branch(&self, session_id: Uuid, branch_id: Uuid) -> Result<(), RomduolError> {
        let mut sessions = self.sessions.write();
        if let Some(cached) = sessions.get_mut(&session_id) {
            if cached.session.branches.iter().any(|b| b.id == branch_id) {
                cached.session.active_branch = branch_id;
                cached.session.updated_at = Utc::now();
                cached.dirty = true;

                // Update database
                let ts = Utc::now().to_rfc3339();
                sqlx::query("UPDATE sessions SET updated_at = ? WHERE id = ?")
                    .bind(&ts)
                    .bind(session_id.to_string())
                    .execute(self.db.pool())
                    .await
                    .map_err(RomduolError::Store)?;

                return Ok(());
            }
        }
        Err(RomduolError::SessionNotFound(format!("Branch {} not found", branch_id)))
    }

    /// Add attached file to session
    pub async fn attach_file(
        &self,
        session_id: Uuid,
        path: String,
        content_hash: Option<String>,
        language_id: Option<String>,
    ) -> Result<Uuid, RomduolError> {
        let file_id = Uuid::v7();
        let now = Utc::now();

        let file = AttachedFile {
            id: file_id,
            path: path.clone(),
            content_hash,
            language_id,
            added_at: now,
        };

        // Save to database
        let file_row = romduol_types::store::AttachedFileRow {
            id: file_id,
            session_id,
            path,
            content_hash: file.content_hash.clone(),
            language_id: file.language_id.clone(),
            added_at: now,
        };
        self.db.add_attached_file(&file_row).await?;

        // Update cache
        let mut sessions = self.sessions.write();
        if let Some(cached) = sessions.get_mut(&session_id) {
            cached.session.attached_files.push(file);
            cached.session.updated_at = now;
            cached.dirty = true;
        }

        Ok(file_id)
    }

    /// Add memory to session
    pub async fn add_memory(
        &self,
        session_id: Uuid,
        category: String,
        title: String,
        content: String,
        relevance_score: f32,
    ) -> Result<Uuid, RomduolError> {
        let memory_id = Uuid::v7();
        let now = Utc::now();

        let memory = romduol_types::store::MemoryEntry {
            id: memory_id,
            session_id,
            category,
            title,
            content,
            relevance_score,
            created_at: now,
            last_accessed: now,
            access_count: 0,
            expires_at: None,
        };

        self.db.add_memory(&memory).await?;

        // Update context window (enforce max 20 sections)
        let mut sessions = self.sessions.write();
        if let Some(cached) = sessions.get_mut(&session_id) {
            if cached.session.context_window.sections.len() < 20 {
                cached.session.context_window.sections.push(ContextSection::Memory {
                    tokens: 500,
                    priority: 150,
                    memory: memory.clone(),
                });
            }
            cached.session.updated_at = now;
            cached.dirty = true;
        }

        Ok(memory_id)
    }

    /// Invoke a skill
    pub async fn invoke_skill(
        &self,
        session_id: Uuid,
        params: SkillInvocationParams,
    ) -> Result<Vec<SkillStepResult>, RomduolError> {
        let session = self.get_session(&session_id).await?
            .ok_or_else(|| RomduolError::SessionNotFound(session_id.to_string()))?;

        // Check active skills limit
        {
            let mut cache = self.sessions.write();
            if let Some(cached) = cache.get_mut(&session_id) {
                if cached.active_skills.len() >= MAX_ACTIVE_SKILLS {
                    return Err(RomduolError::Agent("Too many active skills".to_string()));
                }
                cached.active_skills.insert(params.skill_id, params.clone());
                cached.dirty = true;
            }
        }

        // Execute skill
        let results = self.skill_executor.execute(&params, &session).await?;

        // Remove from active skills
        {
            let mut cache = self.sessions.write();
            if let Some(cached) = cache.get_mut(&session_id) {
                cached.active_skills.remove(&params.skill_id);
                cached.dirty = true;
            }
        }

        // Log activity
        self.db
            .log_activity(&romduol_types::store::ActivityLogRow {
                id: Uuid::v7(),
                session_id,
                event_type: "skill_invoked".to_string(),
                event_data: serde_json::json!({
                    "skill_id": params.skill_id,
                    "step_count": results.len()
                }),
                created_at: Utc::now(),
            })
            .await?;

        Ok(results)
    }

    /// Register an MCP server (lazy connection)
    pub async fn register_mcp(&self, config: MCPServerConfig) -> Result<(), RomduolError> {
        self.mcp_gateway.register(config).await
            .map_err(|e| RomduolError::Mcp(e.to_string()))
    }

    /// Connect to MCP server (eager connection)
    pub async fn connect_mcp(&self, config: MCPServerConfig) -> Result<(), RomduolError> {
        self.mcp_gateway.connect(config).await
            .map_err(|e| RomduolError::Mcp(e.to_string()))
    }

    /// Disconnect from MCP server
    pub async fn disconnect_mcp(&self, server_id: &str) -> Result<(), RomduolError> {
        self.mcp_gateway.disconnect(server_id).await;
        Ok(())
    }

    /// List available MCP tools
    pub async fn list_mcp_tools(&self, server_id: &str) -> Result<Vec<romduol_types::mcp::MCPTool>, RomduolError> {
        let tools = self.mcp_gateway.list_tools(server_id).await
            .map_err(|e| RomduolError::Mcp(e.to_string()))?;

        // Convert rmcp::model::Tool to MCPTool
        let mcp_tools: Vec<romduol_types::mcp::MCPTool> = tools.into_iter().map(|t| {
            romduol_types::mcp::MCPTool {
                name: t.name,
                description: t.description.unwrap_or_default(),
                input_schema: t.input_schema.unwrap_or_default(),
            }
        }).collect();

        Ok(mcp_tools)
    }

    /// Discover skills in a directory
    pub async fn discover_skills(&self, path: &std::path::Path) -> Result<Vec<SkillManifest>, RomduolError> {
        SkillParser::discover(path)
    }

    /// Delete a session (soft delete)
    pub async fn delete_session(&self, session_id: Uuid) -> Result<(), RomduolError> {
        self.db.delete_session(&session_id.to_string()).await?;
        self.sessions.write().pop(&session_id);
        Ok(())
    }

    /// Get session state for health checks
    pub async fn get_session_state(&self, session_id: &Uuid) -> Result<Option<SessionState>, RomduolError> {
        if let Some(cached) = self.sessions.read().get(session_id) {
            return Ok(Some(cached.session.state));
        }

        let row = self.db.get_session(&session_id.to_string()).await?;
        Ok(row.map(|r| match r.state.as_str() {
            "Created" => SessionState::Created,
            "Loading" => SessionState::Loading,
            "Busy" => SessionState::Busy,
            "Done" => SessionState::Done,
            "Error" => SessionState::Error,
            _ => SessionState::Ready,
        }))
    }

    /// Force persist all dirty sessions to database
    pub async fn flush(&self) -> Result<(), RomduolError> {
        let mut cache = self.sessions.write();
        let dirty_sessions: Vec<AgentSession> = cache
            .iter_mut()
            .filter_map(|(_, cached)| {
                if cached.dirty {
                    cached.dirty = false;
                    Some(cached.session.clone())
                } else {
                    None
                }
            })
            .collect();

        for session in dirty_sessions {
            if let Err(e) = Self::persist_session(&self.db, &session).await {
                warn!(session_id = %session.id, error = %e, "Failed to persist session on flush");
            }
        }

        Ok(())
    }

    /// Get cache statistics for monitoring
    pub fn cache_stats(&self) -> CacheStats {
        let cache = self.sessions.read();
        CacheStats {
            size: cache.len(),
            capacity: MAX_CACHED_SESSIONS,
        }
    }
}

/// Cache statistics
#[derive(Debug, Clone)]
pub struct CacheStats {
    pub size: usize,
    pub capacity: usize,
}

/// Estimate token count for a message
fn estimate_tokens(message: &Message) -> usize {
    match &message.content {
        MessageContent::Text { text } => text.len() / 4,
        MessageContent::ToolCall { call } => {
            serde_json::to_string(call).map(|s| s.len() / 4).unwrap_or(100)
        }
        MessageContent::ToolResult { result } => {
            serde_json::to_string(result).map(|s| s.len() / 4).unwrap_or(100)
        }
        MessageContent::Diff { diff } => {
            (diff.original.len() + diff.modified.len()) / 4
        }
    }
}

// Re-export for convenience
pub use romduol_types::agent::*;