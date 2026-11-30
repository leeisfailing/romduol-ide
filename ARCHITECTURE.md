# Romduol IDE - Architecture Document

## Overview

This document describes the technical architecture for transforming VS Code (Code-OSS) into Romduol IDE - a Cambodian-branded, AI-powered IDE with dual modes (IDE Mode + Agent Mode), Rust backend services, and provider-independent AI.

---

## 1. High-Level Architecture

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                           ROMDUOL IDE ARCHITECTURE                          │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                             │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │                    ELECTRON MAIN PROCESS                            │   │
│  │  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐              │   │
│  │  │ Window Mgmt  │  │ Native APIs  │  │ IPC Router   │              │   │
│  │  │ (BrowserWin) │  │ (Node/OS)    │  │ (JSON-RPC)   │              │   │
│  │  └──────────────┘  └──────────────┘  └──────┬───────┘              │   │
│  └─────────────────────────────────────────────│──────────────────────┘   │
│                                                │                          │
│                                                ▼                          │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │                      RUST SIDECAR (romduol-core)                    │   │
│  │  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐              │   │
│  │  │ Agent Host   │  │ MCP Gateway  │  │ SQLite Store │              │   │
│  │  │ (Session     │  │ (stdio/SSE/  │  │ (Sessions,   │              │   │
│  │  │  Management) │  │  WS)         │  │  Skills,     │              │   │
│  │  └──────────────┘  └──────────────┘  │  Memory)     │              │   │
│  │  ┌──────────────┐  ┌──────────────┐  └──────────────┘              │   │
│  │  │ LLM Router   │  │ Tool         │                                │   │
│  │  │ (Multi-      │  │ Executor     │                                │   │
│  │  │  provider)   │  │ (File/Term/  │                                │   │
│  │  └──────────────┘  │  Search/MCP) │                                │   │
│  │                    └──────────────┘                                │   │
│  └─────────────────────────────────────────────────────────────────────┘   │
│                                                │                          │
│                                                ▼                          │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │                    ELECTRON RENDERER PROCESS                        │   │
│  │  ┌─────────────────────────────────────────────────────────────┐   │   │
│  │  │                    WORKBENCH (TypeScript)                   │   │   │
│  │  │  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────────┐  │   │   │
│  │  │  │  Base    │ │ Platform │ │ Editor   │ │ Workbench    │  │   │   │
│  │  │  │  Layer   │ │ Layer    │ │ Layer    │ │ Layer        │  │   │   │
│  │  │  └──────────┘ └──────────┘ └──────────┘ └──────────────┘  │   │   │
│  │  │         ▲            ▲            ▲              ▲         │   │   │
│  │  │         │            │            │              │         │   │   │
│  │  │  ┌──────┴──────┐ ┌───┴────┐ ┌────┴────┐ ┌──────┴──────┐  │   │   │
│  │  │  │ IDE Mode    │ │Agent   │ │Shared   │ │Romduol      │  │   │   │
│  │  │  │ Contributions│ │Mode    │ │Services │ │Services     │  │   │   │
│  │  │  │ (Explorer,  │ │Contrib │ │(Editor, │ │(AgentHost,  │  │   │   │
│  │  │  │  Search,    │ │(Chat,  │ │ Terminal,│ │ Skills,    │  │   │   │
│  │  │  │  SCM, Debug)│ │ Composer│ │ Git,    │ │ MCP, LLM)  │  │   │   │
│  │  │  └─────────────┘ └────────┘ └─────────┘ └─────────────┘  │   │   │
│  │  └─────────────────────────────────────────────────────────────┘   │   │
│  └─────────────────────────────────────────────────────────────────────┘   │
│                                                                             │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Process Architecture

### 2.1 Electron Processes

| Process | Responsibility | Technology |
|---------|----------------|------------|
| **Main** | Window lifecycle, native menus, protocol handlers, IPC router, auto-updater | TypeScript + Node.js |
| **Renderer (Workbench)** | UI, editor, extensions, language services, debug, SCM | TypeScript (VS Code workbench) |
| **Extension Host** | Extension isolation, API proxy | Node.js (separate process) |
| **Rust Sidecar** | Agent host, MCP gateway, LLM router, tool executor, SQLite | Rust (tokio, tauri-style) |

### 2.2 IPC Communication (JSON-RPC 2.0)

```
Renderer ←── JSON-RPC over Electron ipcMain/ipcRenderer ──→ Main ←── JSON-RPC over stdin/stdout ──→ Rust Sidecar
```

#### Channel Design
```typescript
// Main ↔ Renderer channels
interface IMainRendererChannels {
  'romduol:agent:createSession': (params: CreateSessionParams) => Session;
  'romduol:agent:sendMessage': (params: SendMessageParams) => AsyncIterable<MessageChunk>;
  'romduol:agent:executeTool': (params: ToolCall) => ToolResult;
  'romduol:mcp:listServers': () => MCPServer[];
  'romduol:mcp:callTool': (params: MCPToolCall) => MCPToolResult;
  'romduol:skills:list': () => Skill[];
  'romduol:skills:execute': (params: SkillExecution) => SkillResult;
  'romduol:settings:get': (key: string) => any;
  'romduol:settings:set': (key: string, value: any) => void;
}

// Main ↔ Rust Sidecar channels (over stdio)
interface IMainRustChannels {
  'agent.host.create': (params: CreateSessionParams) => Session;
  'agent.host.message': (params: SendMessageParams) => AsyncIterable<MessageChunk>;
  'agent.host.tool.execute': (params: ToolCall) => ToolResult;
  'mcp.gateway.connect': (server: MCPServerConfig) => Connection;
  'mcp.gateway.call': (params: MCPToolCall) => MCPToolResult;
  'llm.router.chat': (request: ChatRequest) => AsyncIterable<ChatChunk>;
  'store.sqlite.query': (sql: string, params: any[]) => Row[];
  'store.sqlite.exec': (sql: string, params: any[]) => void;
}
```

---

## 3. Rust Workspace Structure (romduol-core)

```
romduol-core/
├── Cargo.toml                    # Workspace root
├── crates/
│   ├── romduol-agent-host/       # Agent session management
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── session.rs        # Session state machine
│   │   │   ├── context.rs        # Context window management
│   │   │   ├── history.rs        # Conversation persistence
│   │   │   └── branch.rs         # Session branching
│   │   └── tests/
│   ├── romduol-mcp-gateway/      # MCP protocol implementation
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── transport/
│   │   │   │   ├── mod.rs
│   │   │   │   ├── stdio.rs      # Local process transport
│   │   │   │   ├── sse.rs        # Server-Sent Events
│   │   │   │   └── ws.rs         # WebSocket transport
│   │   │   ├── registry.rs       # Server discovery/registration
│   │   │   ├── sandbox.rs        # Process isolation
│   │   │   └── protocol.rs       # MCP types/serialization
│   │   └── tests/
│   ├── romduol-llm-router/       # Multi-provider LLM abstraction
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── provider.rs       # Provider trait
│   │   │   ├── anthropic.rs      # Anthropic implementation
│   │   │   ├── openai.rs         # OpenAI implementation
│   │   │   ├── google.rs         # Google Gemini
│   │   │   ├── ollama.rs         # Local Ollama
│   │   │   ├── openrouter.rs     # OpenRouter gateway
│   │   │   ├── router.rs         # Request routing/load balancing
│   │   │   ├── streaming.rs      # SSE/stream parsing
│   │   │   └── tokens.rs         # Token counting/caching
│   │   └── tests/
│   ├── romduol-tool-executor/    # Tool execution engine
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── filesystem.rs     # File read/write/glob/grep
│   │   │   ├── terminal.rs       # Command execution
│   │   │   ├── search.rs         # ripgrep integration
│   │   │   ├── git.rs            # Git operations
│   │   │   ├── mcp.rs            # MCP tool proxy
│   │   │   ├── approval.rs       # User consent flow
│   │   │   └── sandbox.rs        # Execution isolation
│   │   └── tests/
│   ├── romduol-skills/           # Skills system
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── manifest.rs       # SKILL.md parsing
│   │   │   ├── registry.rs       # Skill discovery/loading
│   │   │   ├── executor.rs       # Skill execution
│   │   │   ├── marketplace.rs    # Open VSX skill search
│   │   │   └── compatibility.rs  # Agent Skills format compat
│   │   └── tests/
│   ├── romduol-store/            # SQLite persistence layer
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── connection.rs     # Connection pool (sqlx)
│   │   │   ├── migrations/       # SQL migrations
│   │   │   ├── sessions.rs       # Session CRUD
│   │   │   ├── skills.rs         # Skill CRUD
│   │   │   ├── memory.rs         # Long-term memory
│   │   │   └── settings.rs       # User settings
│   │   └── tests/
│   ├── romduol-ipc/              # JSON-RPC 2.0 implementation
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── codec.rs          # Message framing
│   │   │   ├── router.rs         # Method dispatch
│   │   │   ├── transport.rs      # stdio/Unix socket/TCP
│   │   │   └── macros.rs         # #[rpc_method] derive
│   │   └── tests/
│   └── romduol-types/            # Shared types (serde, schemars)
│       ├── src/
│       │   ├── lib.rs
│       │   ├── agent.rs
│       │   ├── mcp.rs
│       │   ├── skills.rs
│       │   ├── llm.rs
│       │   └── store.rs
│       └── tests/
├── build.rs                      # Build-time code gen
├── xtask/                        # Build automation
└── tests/                        # Integration tests
```

### 3.2 Key Dependencies (Cargo.toml)

```toml
[workspace]
members = [
    "crates/romduol-agent-host",
    "crates/romduol-mcp-gateway",
    "crates/romduol-llm-router",
    "crates/romduol-tool-executor",
    "crates/romduol-skills",
    "crates/romduol-store",
    "crates/romduol-ipc",
    "crates/romduol-types",
]

[workspace.dependencies]
# Async runtime
tokio = { version = "1.38", features = ["full", "tracing"] }
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }

# Serialization
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
schemars = "0.8"  # JSON Schema generation

# Database
sqlx = { version = "0.7", features = ["runtime-tokio-rustls", "sqlite", "migrate", "chrono", "uuid", "json"] }
sqlite = "0.36"

# HTTP/Networking
reqwest = { version = "0.12", features = ["json", "rustls-tls", "stream", "gzip"] }
hyper = { version = "1.0", features = ["full", "rustls"] }
async-tungstenite = "0.21"

# MCP
rmcp = "0.2"  # Model Context Protocol SDK

# CLI/Config
clap = { version = "4.5", features = ["derive", "env"] }
config = "0.14"
dirs = "5.0"

# Security
ring = "0.17"
zeroize = "1.8"

# Utilities
anyhow = "1.0"
thiserror = "1.0"
uuid = { version = "1.8", features = ["serde", "v4", "v7"] }
chrono = { version = "0.4", features = ["serde"] }
glob = "0.3"
ignore = "0.4"
```

---

## 4. Agent Host Architecture

### 4.1 Session State Machine

```
┌─────────┐     ┌─────────┐     ┌─────────┐     ┌─────────┐     ┌─────────┐
│ CREATED │────▶│ LOADING │────▶│  READY  │────▶│ BUSY    │────▶│  DONE   │
└─────────┘     └─────────┘     └─────────┘     └─────────┘     └─────────┘
      │                                           │               ▲
      │                                           ▼               │
      │                                      ┌─────────┐          │
      └──────────────────────────────────────▶│  ERROR  │──────────┘
                                               └─────────┘
```

### 4.2 Session Data Model

```rust
// romduol-types/src/agent.rs
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentSession {
    pub id: Uuid,
    pub name: String,
    pub mode: SessionMode,           // IDE | Agent
    pub provider: ProviderConfig,    // Selected LLM provider
    pub model: ModelDescriptor,      // Selected model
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: Uuid,
    pub role: MessageRole,           // User | Assistant | System | Tool
    pub content: MessageContent,     // Text | ToolCall | ToolResult | Diff
    pub timestamp: DateTime<Utc>,
    pub branch_id: Uuid,
    pub parent_id: Option<Uuid>,     // For branching
    pub metadata: MessageMetadata,
}
```

### 4.3 Context Window Management

```rust
// romduol-agent-host/src/context.rs
pub struct ContextWindow {
    pub max_tokens: usize,           // Model limit (e.g., 200k)
    pub reserved_tokens: usize,      // For response + tools
    pub strategy: ContextStrategy,   // Sliding | Summarize | Priority
    pub sections: Vec<ContextSection>,
}

pub enum ContextSection {
    SystemPrompt { tokens: usize, priority: u8, content: String },
    UserMessage { tokens: usize, priority: u8, message: Message },
    ToolResult { tokens: usize, priority: u8, result: ToolResult },
    AttachedFile { tokens: usize, priority: u8, file: AttachedFile },
    SkillContext { tokens: usize, priority: u8, skill: SkillRef },
    Memory { tokens: usize, priority: u8, memory: MemoryEntry },
}

impl ContextWindow {
    pub fn build_prompt(&self, model: &ModelDescriptor) -> Vec<Message> {
        // 1. Reserve space for response
        let available = self.max_tokens - self.reserved_tokens;
        
        // 2. Sort sections by priority
        let mut sections = self.sections.clone();
        sections.sort_by_key(|s| -(s.priority() as i32));
        
        // 3. Greedy fill with summarization fallback
        let mut result = Vec::new();
        let mut used = 0;
        
        for section in sections {
            if used + section.tokens() <= available {
                result.push(section.to_message());
                used += section.tokens();
            } else if section.can_summarize() {
                let summary = section.summarize(available - used);
                if !summary.is_empty() {
                    result.push(summary);
                    used += summary.token_count();
                }
            }
        }
        
        result
    }
}
```

---

## 5. MCP Integration (via rmcp)

### 5.1 Architecture

```
┌────────────────────────────────────────────────────────────────┐
│                    ROMDUOL MCP GATEWAY                         │
├────────────────────────────────────────────────────────────────┤
│                                                                │
│  ┌──────────────┐    ┌──────────────┐    ┌──────────────┐    │
│  │  Discovery   │    │  Registry    │    │  Sandbox     │    │
│  │  Service     │───▶│  Service     │───▶│  Manager     │    │
│  └──────────────┘    └──────────────┘    └──────────────┘    │
│         │                   │                   │             │
│         ▼                   ▼                   ▼             │
│  ┌──────────────────────────────────────────────────────┐    │
│  │              TRANSPORT LAYER                         │    │
│  │  ┌─────────┐  ┌─────────┐  ┌─────────┐  ┌────────┐  │    │
│  │  │ stdio   │  │   SSE   │  │   WS    │  │ HTTP   │  │    │
│  │  │ (local) │  │ (remote)│  │ (gateway)│ │ (API)  │  │    │
│  │  └─────────┘  └─────────┘  └─────────┘  └────────┘  │    │
│  └──────────────────────────────────────────────────────┘    │
│                                                                │
└────────────────────────────────────────────────────────────────┘
```

### 5.2 Server Discovery

```rust
// romduol-mcp-gateway/src/registry.rs
pub struct MCPRegistry {
    // Discovery sources (in priority order)
    workspace_config: WorkspaceMCPConfig,    // .vscode/mcp.json, .romduol/mcp.json
    global_config: GlobalMCPConfig,          // ~/.romduol/mcp/servers.json
    extension_servers: Vec<ExtensionMCPServer>, // Contributed by extensions
    remote_registry: Option<RemoteRegistry>, // Open VSX-compatible
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MCPServerConfig {
    pub id: String,
    pub name: String,
    pub transport: TransportConfig,
    pub capabilities: ServerCapabilities,
    pub sandbox: SandboxProfile,
    pub env: HashMap<String, String>,
    pub auto_start: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TransportConfig {
    Stdio { command: String, args: Vec<String>, cwd: Option<String> },
    SSE { url: String, headers: HashMap<String, String> },
    WebSocket { url: String, protocols: Vec<String> },
    HTTP { url: String, headers: HashMap<String, String> },
}
```

### 5.3 Sandboxing

```rust
// romduol-mcp-gateway/src/sandbox.rs
pub struct SandboxProfile {
    pub allow_network: bool,
    pub allow_file_read: Vec<PathBuf>,
    pub allow_file_write: Vec<PathBuf>,
    pub allow_exec: Vec<String>,
    pub max_memory_mb: u64,
    pub max_cpu_percent: u8,
    pub timeout_secs: u64,
    pub seccomp_profile: Option<String>,  // Linux
    pub job_object: bool,                  // Windows
    pub sandbox_exe: bool,                 // macOS
}

impl SandboxManager {
    pub async fn spawn_server(&self, config: MCPServerConfig) -> Result<ChildProcess> {
        let profile = config.sandbox.unwrap_or_default();
        
        #[cfg(target_os = "linux")]
        return self.spawn_linux(&config, &profile).await;
        
        #[cfg(target_os = "macos")]
        return self.spawn_macos(&config, &profile).await;
        
        #[cfg(target_os = "windows")]
        return self.spawn_windows(&config, &profile).await;
    }
}
```

---

## 6. Skills System

### 6.1 Skill Manifest (SKILL.md)

```rust
// romduol-skills/src/manifest.rs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillManifest {
    // Required
    pub name: String,
    pub description: String,
    pub version: String,
    
    // Optional metadata
    pub author: Option<String>,
    pub category: Option<SkillCategory>,
    pub tags: Vec<String>,
    pub homepage: Option<String>,
    pub repository: Option<String>,
    pub license: Option<String>,
    
    // Arguments (Agent Skills compatible)
    pub arguments: Vec<SkillArgument>,
    
    // Triggers (for automation)
    pub triggers: Vec<SkillTrigger>,
    
    // Execution
    pub entrypoint: SkillEntrypoint,
    
    // Dependencies
    pub dependencies: Vec<SkillDependency>,
    
    // Compatibility
    #[serde(rename = "agentSkills")]
    pub agent_skills_compat: Option<AgentSkillsCompat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillArgument {
    pub name: String,
    pub arg_type: ArgumentType,
    pub required: bool,
    pub default: Option<serde_json::Value>,
    pub description: String,
    pub enum_values: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SkillEntrypoint {
    Prompt { template: String },
    Script { path: String, interpreter: Option<String> },
    Command { command: String, args: Vec<String> },
    Composite { steps: Vec<SkillStep> },
}
```

### 6.2 Skill Execution

```rust
// romduol-skills/src/executor.rs
pub struct SkillExecutor {
    registry: SkillRegistry,
    tool_executor: Arc<ToolExecutor>,
    llm_router: Arc<LLMRouter>,
    store: Arc<SkillStore>,
}

impl SkillExecutor {
    pub async fn execute(&self, skill: &SkillManifest, args: HashMap<String, serde_json::Value>) -> SkillResult {
        match &skill.entrypoint {
            SkillEntrypoint::Prompt { template } => {
                let rendered = self.render_template(template, &args)?;
                let response = self.llm_router.chat(rendered).await?;
                Ok(SkillResult::Text(response))
            }
            SkillEntrypoint::Script { path, interpreter } => {
                self.execute_script(path, interpreter, &args).await
            }
            SkillEntrypoint::Command { command, args: cmd_args } => {
                self.execute_command(command, cmd_args, &args).await
            }
            SkillEntrypoint::Composite { steps } => {
                self.execute_composite(steps, &args).await
            }
        }
    }
}
```

---

## 7. LLM Router (Provider Independence)

### 7.1 Provider Trait

```rust
// romduol-llm-router/src/provider.rs
#[async_trait]
pub trait LLMProvider: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn models(&self) -> Vec<ModelDescriptor>;
    
    async fn authenticate(&self, config: &ProviderConfig) -> Result<AuthResult>;
    async fn validate_connection(&self) -> Result<()>;
    
    async fn chat(&self, request: ChatRequest) -> Result<BoxStream<ChatChunk>>;
    async fn count_tokens(&self, messages: &[Message]) -> Result<usize>;
    
    fn supports_streaming(&self) -> bool { true }
    fn supports_tools(&self) -> bool { true }
    fn supports_vision(&self) -> bool { false }
    fn supports_reasoning(&self) -> bool { false }
    fn max_context_window(&self) -> usize;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Option<Vec<ToolDefinition>>,
    pub tool_choice: Option<ToolChoice>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<usize>,
    pub stream: bool,
    pub metadata: HashMap<String, serde_json::Value>,
}
```

### 7.2 Router Implementation

```rust
// romduol-llm-router/src/router.rs
pub struct LLMRouter {
    providers: HashMap<String, Box<dyn LLMProvider>>,
    default_provider: String,
    fallback_chain: Vec<String>,
    load_balancer: LoadBalancer,
    cache: TokenCache,
}

impl LLMRouter {
    pub async fn chat(&self, request: ChatRequest) -> Result<BoxStream<ChatChunk>> {
        let provider_id = request.metadata
            .get("provider")
            .and_then(|v| v.as_str())
            .unwrap_or(&self.default_provider);
        
        let provider = self.providers.get(provider_id)
            .ok_or_else(|| Error::ProviderNotFound(provider_id.to_string()))?;
        
        // Check cache for token count
        let cache_key = self.cache.key(&request);
        if let Some(cached) = self.cache.get(&cache_key).await {
            // Use cached response if applicable
        }
        
        // Execute with fallback
        self.execute_with_fallback(provider_id, request).await
    }
    
    async fn execute_with_fallback(&self, primary: &str, request: ChatRequest) -> Result<BoxStream<ChatChunk>> {
        let mut chain = vec![primary.to_string()];
        chain.extend(self.fallback_chain.iter().filter(|p| *p != primary).cloned());
        
        let mut last_error = None;
        for provider_id in chain {
            if let Some(provider) = self.providers.get(&provider_id) {
                match provider.chat(request.clone()).await {
                    Ok(stream) => return Ok(stream),
                    Err(e) => {
                        tracing::warn!(provider = %provider_id, error = %e, "Provider failed, trying fallback");
                        last_error = Some(e);
                    }
                }
            }
        }
        
        Err(last_error.unwrap_or_else(|| Error::NoProvidersAvailable))
    }
}
```

---

## 8. SQLite Persistence Schema

```sql
-- romduol-store/src/migrations/001_initial.sql

-- Sessions table
CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('IDE', 'Agent')),
    provider_id TEXT NOT NULL,
    model_id TEXT NOT NULL,
    context_window_json TEXT NOT NULL,
    active_branch_id TEXT NOT NULL,
    settings_json TEXT NOT NULL,
    metadata_json TEXT,
    created_at TEXT NOT NULL,  -- ISO8601
    updated_at TEXT NOT NULL
);

-- Session branches
CREATE TABLE session_branches (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    parent_branch_id TEXT REFERENCES session_branches(id),
    base_message_id TEXT,
    created_at TEXT NOT NULL
);

-- Messages (conversation history)
CREATE TABLE messages (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL REFERENCES session_branches(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('User', 'Assistant', 'System', 'Tool')),
    content_json TEXT NOT NULL,
    parent_id TEXT REFERENCES messages(id),
    metadata_json TEXT,
    timestamp TEXT NOT NULL,
    token_count INTEGER
);

-- Attached files
CREATE TABLE attached_files (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    content_hash TEXT,
    language_id TEXT,
    added_at TEXT NOT NULL
);

-- Active skills per session
CREATE TABLE session_skills (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    skill_id TEXT NOT NULL,
    skill_version TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT 1,
    config_json TEXT,
    PRIMARY KEY (session_id, skill_id)
);

-- MCP servers
CREATE TABLE mcp_servers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    transport_json TEXT NOT NULL,
    capabilities_json TEXT NOT NULL,
    sandbox_json TEXT,
    env_json TEXT,
    auto_start BOOLEAN NOT NULL DEFAULT 0,
    enabled BOOLEAN NOT NULL DEFAULT 1,
    source TEXT NOT NULL CHECK (source IN ('workspace', 'global', 'extension', 'remote')),
    added_at TEXT NOT NULL
);

-- Skills registry (installed skills)
CREATE TABLE skills (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    version TEXT NOT NULL,
    manifest_json TEXT NOT NULL,
    source_path TEXT,
    source_type TEXT CHECK (source_type IN ('builtin', 'local', 'marketplace', 'git')),
    installed_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- Long-term memory
CREATE TABLE memories (
    id TEXT PRIMARY KEY,
    session_id TEXT REFERENCES sessions(id) ON DELETE SET NULL,
    type TEXT NOT NULL CHECK (type IN ('fact', 'preference', 'pattern', 'context')),
    key TEXT NOT NULL,
    value_json TEXT NOT NULL,
    confidence REAL NOT NULL DEFAULT 1.0,
    access_count INTEGER NOT NULL DEFAULT 0,
    last_accessed TEXT,
    created_at TEXT NOT NULL,
    expires_at TEXT
);

-- User settings
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope IN ('user', 'workspace', 'session')),
    updated_at TEXT NOT NULL
);

-- Indexes
CREATE INDEX idx_messages_session_branch ON messages(session_id, branch_id);
CREATE INDEX idx_messages_timestamp ON messages(timestamp);
CREATE INDEX idx_memories_session_type ON memories(session_id, type);
CREATE INDEX idx_settings_scope ON settings(scope);
```

---

## 9. TypeScript Workbench Integration

### 9.1 Romduol Services (New)

```typescript
// src/vs/workbench/services/romduol/common/romduolService.ts
export interface IRomduolService {
    readonly _serviceBrand: undefined;
    
    // Agent Host
    createSession(params: CreateSessionParams): Promise<AgentSession>;
    getSession(id: string): Promise<AgentSession | undefined>;
    listSessions(): Promise<AgentSession[]>;
    deleteSession(id: string): Promise<void>;
    forkSession(id: string, name: string): Promise<AgentSession>;
    
    // Chat
    sendMessage(sessionId: string, message: ChatMessage): AsyncIterable<ChatChunk>;
    cancelGeneration(sessionId: string): Promise<void>;
    
    // Tools
    executeTool(call: ToolCall): Promise<ToolResult>;
    
    // Skills
    listSkills(): Promise<Skill[]>;
    installSkill(source: SkillSource): Promise<Skill>;
    uninstallSkill(id: string): Promise<void>;
    executeSkill(skillId: string, args: Record<string, any>): Promise<SkillResult>;
    
    // MCP
    listMCPServers(): Promise<MCPServer[]>;
    addMCPServer(config: MCPServerConfig): Promise<MCPServer>;
    removeMCPServer(id: string): Promise<void>;
    callMCPTool(serverId: string, tool: string, args: any): Promise<any>;
    
    // LLM
    listProviders(): Promise<LLMProvider[]>;
    setDefaultProvider(providerId: string): Promise<void>;
    getModels(providerId: string): Promise<ModelDescriptor[]>;
    
    // Settings
    getSetting<T>(key: string): Promise<T | undefined>;
    setSetting<T>(key: string, value: T): Promise<void>;
}

// src/vs/workbench/services/romduol/browser/romduolServiceImpl.ts
export class RomduolServiceImpl implements IRomduolService {
    private ipcClient: IIPCClient;
    
    async createSession(params: CreateSessionParams): Promise<AgentSession> {
        return this.ipcClient.call('romduol:agent:createSession', params);
    }
    
    async *sendMessage(sessionId: string, message: ChatMessage): AsyncIterable<ChatChunk> {
        for await (const chunk of this.ipcClient.stream('romduol:agent:sendMessage', { sessionId, message })) {
            yield chunk;
        }
    }
    // ... other methods
}
```

### 9.2 Mode Switching

```typescript
// src/vs/workbench/contrib/romduol/browser/modeService.ts
export enum RomduolMode {
    IDE = 'ide',
    Agent = 'agent'
}

export interface IModeService {
    readonly _serviceBrand: undefined;
    readonly currentMode: RomduolMode;
    readonly onModeChange: Event<RomduolMode>;
    
    setMode(mode: RomduolMode): Promise<void>;
    toggleMode(): Promise<void>;
}

// Implementation registers different contributions based on mode
// IDE Mode: Explorer, Search, SCM, Debug, Extensions, Terminal
// Agent Mode: SessionBar, ChatView, Composer, ContextPanel
```

### 9.3 UI Contributions

```typescript
// src/vs/workbench/contrib/romduol/browser/romduolContribution.ts
export class RomduolContribution implements IWorkbenchContribution {
    constructor(
        @IModeService private readonly modeService: IModeService,
        @IViewDescriptorService private readonly viewDescriptorService: IViewDescriptorService,
    ) {}
    
    async startup(): Promise<void> {
        // Register mode-specific views
        this.registerViews();
        
        // Listen for mode changes
        this.modeService.onModeChange(mode => this.onModeChange(mode));
    }
    
    private registerViews(): void {
        // IDE Mode views
        this.viewDescriptorService.registerViewDescriptor(
            { id: 'romduol.explorer', ... },
            ViewContainerLocation.Sidebar
        );
        
        // Agent Mode views
        this.viewDescriptorService.registerViewDescriptor(
            { id: 'romduol.sessionBar', ... },
            ViewContainerLocation.Sidebar
        );
        this.viewDescriptorService.registerViewDescriptor(
            { id: 'romduol.chatView', ... },
            ViewContainerLocation.Panel
        );
        this.viewDescriptorService.registerViewDescriptor(
            { id: 'romduol.contextPanel', ... },
            ViewContainerLocation.Sidebar
        );
    }
    
    private onModeChange(mode: RomduolMode): void {
        // Show/hide views based on mode
        const viewsToShow = mode === RomduolMode.Agent 
            ? ['romduol.sessionBar', 'romduol.chatView', 'romduol.contextPanel']
            : ['romduol.explorer', 'workbench.view.search', 'workbench.view.scm'];
        
        const viewsToHide = mode === RomduolMode.Agent
            ? ['romduol.explorer', 'workbench.view.search', 'workbench.view.scm']
            : ['romduol.sessionBar', 'romduol.chatView', 'romduol.contextPanel'];
        
        viewsToShow.forEach(id => this.viewDescriptorService.showView(id, true));
        viewsToHide.forEach(id => this.viewDescriptorService.showView(id, false));
    }
}
```

---

## 10. Build & Packaging

### 10.1 Modified Gulp Tasks

```typescript
// build/gulpfile.romduol.ts
import { task, series, parallel } from 'gulp';
import { compileRomduolCore } from './lib/romduol-core';

// Rust sidecar compilation
task('compile:romduol-core', async () => {
    await compileRomduolCore({
        target: process.platform === 'win32' ? 'x86_64-pc-windows-msvc' :
                process.platform === 'darwin' ? 'x86_64-apple-darwin' :
                'x86_64-unknown-linux-gnu',
        release: true,
        features: ['agent-host', 'mcp-gateway', 'llm-router', 'tool-executor', 'skills', 'store', 'ipc'],
    });
});

// Product configuration
task('configure:product', () => {
    return configureProduct({
        nameShort: 'Romduol',
        nameLong: 'Romduol IDE',
        applicationName: 'romduol',
        dataFolderName: '.romduol',
        urlProtocol: 'romduol',
        // ... all product.json overrides
    });
});

// Packaging
task('package:romduol', series(
    'compile:romduol-core',
    'configure:product',
    'compile:electron',
    'compile:extensions',
    'bundle:romduol-core',  // Copies rust binary to .build/romduol-core
    'package:electron'
));
```

### 10.2 Product Configuration (product.json)

```json
{
  "nameShort": "Romduol",
  "nameLong": "Romduol IDE",
  "applicationName": "romduol",
  "dataFolderName": ".romduol",
  "urlProtocol": "romduol",
  "quality": "stable",
  "licenseName": "MIT",
  "licenseUrl": "https://github.com/romduol/romduol/blob/main/LICENSE.txt",
  "win32AppUserModelId": "Romduol.Romduol",
  "win32DirName": "Romduol",
  "win32NameVersion": "Romduol",
  "darwinBundleIdentifier": "com.romduol.ide",
  "linuxDesktopName": "romduol",
  "reportIssueUrl": "https://github.com/romduol/romduol/issues/new",
  "extensionsGallery": {
    "serviceUrl": "https://open-vsx.org/vscode/gallery",
    "itemUrl": "https://open-vsx.org/vscode/item",
    "cacheUrl": "https://open-vsx.org/vscode/gallery/-/cache",
    "controlUrl": "",
    "recommendationsUrl": "https://open-vsx.org/api/recommendations"
  },
  "defaultChatAgent": {
    "extensionId": "romduol.romduol-chat",
    "chatExtensionId": "romduol.romduol-chat",
    "provider": {
      "default": {
        "id": "anthropic",
        "name": "Anthropic"
      }
    },
    "providerScopes": []
  },
  "builtInExtensions": [
    "romduol.theme-romduol-dark",
    "romduol.theme-romduol-light",
    "romduol.romduol-chat",
    "romduol.romduol-agent",
    "romduol.romduol-skills",
    "romduol.romduol-mcp"
  ]
}
```

---

## 11. Security Architecture

### 11.1 Threat Model

| Threat | Mitigation |
|--------|------------|
| Malicious extension | Extension sandbox, permission model, signed VSIX |
| MCP server compromise | Process sandbox, capability-based allowlist, network deny |
| Prompt injection | Input sanitization, tool approval, output validation |
| Data exfiltration | Local-first, encrypted storage, no telemetry by default |
| Supply chain attack | SBOM, pinned deps, signed releases, reproducible builds |
| MITM on updates | Signed updates, TLS pinning, signature verification |

### 11.2 Security Boundaries

```
┌─────────────────────────────────────────────────────────────┐
│                    TRUST BOUNDARIES                         │
├─────────────────────────────────────────────────────────────┤
│                                                             │
│  ┌─────────────────┐    ┌─────────────────┐                │
│  │  UNTRUSTED      │    │  TRUSTED        │                │
│  │  (Extensions,   │    │  (Core,         │                │
│  │   User Code,    │    │   Rust Sidecar, │                │
│  │   MCP Servers)  │    │   Main Process) │                │
│  └────────┬────────┘    └────────┬────────┘                │
│           │                      │                          │
│           │   IPC (JSON-RPC)     │                          │
│           │   Capability Checks  │                          │
│           ▼                      ▼                          │
│  ┌─────────────────────────────────────────┐               │
│  │         APPROVAL / SANDBOX LAYER        │               │
│  │  • User consent for tools               │               │
│  │  • File system allowlists               │               │
│  │  • Network deny-by-default              │               │
│  │  • Process isolation (Rust sidecar)     │               │
│  └─────────────────────────────────────────┘               │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

---

## 12. Configuration & Settings

### 12.1 Settings Schema (package.json contributes)

```json
{
  "configuration": {
    "title": "Romduol",
    "properties": {
      "romduol.mode": {
        "type": "string",
        "enum": ["ide", "agent"],
        "default": "ide",
        "description": "Default mode on startup"
      },
      "romduol.agent.defaultProvider": {
        "type": "string",
        "default": "anthropic",
        "description": "Default LLM provider"
      },
      "romduol.agent.defaultModel": {
        "type": "string",
        "default": "claude-3-5-sonnet-latest",
        "description": "Default model"
      },
      "romduol.agent.autoSaveSessions": {
        "type": "boolean",
        "default": true,
        "description": "Auto-save agent sessions"
      },
      "romduol.mcp.enabled": {
        "type": "boolean",
        "default": true
      },
      "romduol.mcp.servers": {
        "type": "array",
        "items": { "$ref": "#/definitions/mcpServerConfig" },
        "default": []
      },
      "romduol.skills.autoDiscover": {
        "type": "boolean",
        "default": true
      },
      "romduol.telemetry.enabled": {
        "type": "boolean",
        "default": false,
        "description": "Enable anonymous usage telemetry"
      },
      "romduol.security.requireApproval": {
        "type": "boolean",
        "default": true,
        "description": "Require approval for tool execution"
      },
      "romduol.security.allowNetwork": {
        "type": "boolean",
        "default": false
      }
    }
  }
}
```

---

## 13. Migration Strategy (VS Code → Romduol)

### 13.1 Phase 0: Foundation (Current)
- [ ] Repository audit complete
- [ ] Architecture documented
- [ ] Technical decisions recorded
- [ ] Build pipeline for Romduol

### 13.2 Phase 1: Core Transformation
- [ ] Fork VS Code repository
- [ ] Apply product.json rebranding
- [ ] Remove Romduol extension + references
- [ ] Configure Open VSX marketplace
- [ ] Build Rust workspace (romduol-core)
- [ ] Implement JSON-RPC IPC layer

### 13.3 Phase 2: Agent Host
- [ ] Session management (CRUD, branching, persistence)
- [ ] Context window management
- [ ] Multi-provider LLM router
- [ ] Tool executor (filesystem, terminal, search, git)
- [ ] SQLite persistence layer

### 13.4 Phase 3: MCP Integration
- [ ] rmcp-based gateway
- [ ] Transport implementations (stdio, SSE, WS)
- [ ] Server discovery (workspace, global, extensions)
- [ ] Sandbox manager
- [ ] Built-in servers (filesystem, terminal, git, search)

### 13.5 Phase 4: Skills System
- [ ] SKILL.md parser (Agent Skills compatible)
- [ ] Skill registry + marketplace
- [ ] Skill executor (prompt, script, command, composite)
- [ ] Built-in skills (review, test, refactor, commit, debug, docs, migrate, security)

### 13.6 Phase 5: Dual-Mode UI
- [ ] Mode service + switching
- [ ] IDE Mode contributions (Explorer, Search, SCM, Debug)
- [ ] Agent Mode contributions (SessionBar, ChatView, Composer, ContextPanel)
- [ ] Romduol branding (icons, colors, splash, onboarding)

### 13.7 Phase 6: Polish & Release
- [ ] Performance optimization
- [ ] Security audit
- [ ] Cross-platform testing
- [ ] Auto-updater
- [ ] Documentation
- [ ] v1.0 release

---

## 14. Decision Records (ADRs)

See [ADRS.md](../ADRS.md) for full Architecture Decision Records with Context, Decision, and Consequences.

| ADR | Title | Status |
|-----|-------|--------|
| ADR-001 | Hard fork vs soft fork strategy | Accepted |
| ADR-002 | External Rust sidecar process | Accepted |
| ADR-003 | JSON-RPC 2.0 over stdio | Accepted |
| ADR-004 | SQLite with sqlx + WAL mode | Accepted |
| ADR-005 | Provider trait-based LLM router | Accepted |
| ADR-006 | rmcp for MCP implementation | Accepted |
| ADR-007 | Agent Skills format compatibility | Accepted |
| ADR-008 | Open VSX + private registry fallback | Accepted |
| ADR-009 | Complete Romduol removal strategy | Accepted |
| ADR-010 | Gulp + pnpm + Cargo workspace build | Accepted |
| ADR-011 | Platform-native sandbox isolation | Accepted |
| ADR-012 | Romduol brand identity system | Accepted |
| ADR-013 | Opt-in local-first telemetry | Accepted |
| ADR-014 | Romduol Settings Sync + self-hosted | Accepted |
| ADR-015 | Web version = editor-only (WASM) | Accepted |

---

*Document Version: 1.1*  
*Status: Phase 0 Complete — Awaiting Review*  
*Cross-references: PRODUCT.md, SECURITY.md, MARKETPLACE.md, ADRS.md, ROADMAP.md*