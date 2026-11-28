# Phase 1.4 Rust Workspace Implementation Plan

## Overview
Complete the Romduol IDE Rust workspace implementation by filling in missing functionality across all 9 crates. The workspace structure, Cargo.toml configuration, database migrations, and JSON-RPC codec are already in place. This plan focuses on implementing the remaining core functionality to achieve a working sidecar binary.

**Reference Documents:** ARCHITECTURE.md §3, ADR-002, ADR-003, ADR-004, ADR-010 (to be created alongside implementation)

---

## Current State Summary

| Crate | Status | Key Gaps |
|-------|--------|----------|
| `romduol-types` | ✅ Complete | All domain types, JSON-RPC, LLM, agent, store, skills, MCP types defined |
| `romduol-ipc` | 🟡 Partial | Transport & framing done; MethodRegistry & run_loop need completion |
| `romduol-store` | 🟡 Partial | Schema & migrations done; repository implementations need integration testing |
| `romduol-agent-host` | 🟡 Partial | In-memory session management done; needs persistence & LLM integration |
| `romduol-tool-executor` | 🟡 Partial | Trait & executor scaffold done; no built-in tools, no sandboxing |
| `romduol-mcp-gateway` | 🟡 Partial | Config types done; connection logic, tool proxying unimplemented |
| `romduol-llm-router` | 🟡 Partial | Router & traits done; no provider implementations (Anthropic, OpenAI, etc.) |
| `romduol-skills` | 🟡 Partial | Discovery & frontmatter parsing done; step execution engine missing |
| `romduol-core` | 🟡 Partial | Binary entry & CLI done; most IPC handlers return "Not implemented" |

---

## Task List

### 1. Workspace Configuration & Documentation
- [ ] **1.1** Verify workspace Cargo.toml includes all 9 crates with correct paths
- [ ] **1.2** Create `ARCHITECTURE.md` documenting system architecture (§3: crate responsibilities, data flow, IPC protocol)
- [ ] **1.3** Create ADR-002: JSON-RPC over stdio with length-prefix framing
- [ ] **1.4** Create ADR-003: SQLite + sqlx for persistence with UUIDv7 primary keys
- [ ] **1.5** Create ADR-004: Provider trait-based LLM routing with fallback chains
- [ ] **1.6** Create ADR-010: SKILL.md as executable skill specification format

### 2. romduol-ipc: Complete JSON-RPC Transport & Dispatch
- [ ] **2.1** Fix `MethodRegistry` handler signature to use `BoxFuture` correctly
- [ ] **2.2** Implement `IpcHandler` trait in romduol-core with full method coverage
- [ ] **2.3** Complete `run_loop_stdio` with proper request/response correlation
- [ ] **2.4** Add support for notifications (server→client push) in `StdioTransport`
- [ ] **2.5** Add request timeout and cancellation support
- [ ] **2.6** Write integration tests for IPC round-trip (request→response, notifications)
- [ ] **2.7** Add framing validation tests (partial reads, oversized frames, malformed JSON)

### 3. romduol-store: Repository Layer & Migration Hardening
- [ ] **3.1** Consolidate migrations: use `001_initial.sql` as canonical, remove duplicate `001_init.sql`
- [ ] **3.2** Add `sqlx::migrate!` macro with proper migration directory path
- [ ] **3.3** Implement repository traits for each domain (Sessions, Messages, Branches, Tools, Memories, Providers, Models, MCP, Skills, Settings)
- [ ] **3.4** Add transaction support for multi-table operations (e.g., session + initial message)
- [ ] **3.5** Implement soft-delete cascade for sessions (messages, branches, tools, files, memories)
- [ ] **3.6** Add FTS5 trigger tests for message search
- [ ] **3.7** Write repository integration tests against real SQLite (tempfile)
- [ ] **3.8** Add connection pooling configuration (max connections, timeouts)

### 4. romduol-agent-host: Session Persistence & LLM Integration
- [ ] **4.1** Add `Database` dependency; implement `SessionRepository` trait
- [ ] **4.2** Implement `create_session` → persist to DB, load on startup
- [ ] **4.3** Implement `send_message` with context window management:
  - [ ] 4.3.1 Build context sections (system prompt, history, tools, files, skills, memories)
  - [ ] 4.3.2 Apply context strategy (Sliding/Summarize/Priority)
  - [ ] 4.3.3 Token counting via LLM router
  - [ ] 4.3.4 Persist messages to DB
- [ ] **4.4** Implement streaming `message.send` IPC handler with `ChatChunk` emission
- [ ] **4.5** Implement session branching (fork, switch, merge)
- [ ] **4.6** Implement attached file management (add, list, remove, content hash)
- [ ] **4.7** Implement long-term memory (add, retrieve, relevance scoring, expiry)
- [ ] **4.8** Add session heartbeat & auto-save background task
- [ ] **4.9** Write integration tests for full session lifecycle

### 5. romduol-tool-executor: Built-in Tools & Sandboxing
- [ ] **5.1** Define built-in tool set:
  - [ ] 5.1.1 `read_file` - read file contents
  - [ ] 5.1.2 `write_file` - create/write file
  - [ ] 5.1.3 `edit_file` - apply unified diff/patch
  - [ ] 5.1.4 `list_dir` - directory listing
  - [ ] 5.1.5 `glob` - file pattern matching
  - [ ] 5.1.6 `grep` - content search
  - [ ] 5.1.7 `run_command` - shell command execution (with allowlist)
  - [ ] 5.1.8 `apply_patch` - git-style patch application
- [ ] **5.2** Implement `Tool` trait for each built-in tool
- [ ] **5.3** Add sandbox profile enforcement:
  - [ ] 5.3.1 Filesystem allowlist/blocklist
  - [ ] 5.3.2 Command allowlist/blocklist
  - [ ] 5.3.3 Network access control
  - [ ] 5.3.4 Execution time limits
  - [ ] 5.3.5 Output size limits
  - [ ] 5.3.6 Environment variable filtering
- [ ] **5.4** Add tool result streaming for long-running commands
- [ ] **5.5** Implement tool call logging to activity_log
- [ ] **5.6** Write unit tests for each tool; integration tests for sandbox violations

### 6. romduol-mcp-gateway: MCP Client Implementation
- [ ] **6.1** Implement `connect()` for stdio transport:
  - [ ] 6.1.1 Spawn child process with pipes
  - [ ] 6.1.2 Initialize MCP session (initialize, negotiate capabilities)
  - [ ] 6.1.3 Store `ServiceClient` in `ServerHandle`
- [ ] **6.2** Implement `connect()` for SSE transport (HTTP client + EventSource)
- [ ] **6.3** Implement `connect()` for WebSocket transport
- [ ] **6.4** Implement tool proxying: `call_tool(server_id, tool_name, args)` → MCP call
- [ ] **6.5** Implement resource reading: `read_resource(server_id, uri)`
- [ ] **6.6** Implement prompt rendering: `get_prompt(server_id, name, args)`
- [ ] **6.7** Add connection lifecycle: reconnection, health checks, graceful shutdown
- [ ] **6.8** Cache tool schemas in DB (`mcp_tools` table) on connect
- [ ] **6.9** Write integration tests with mock MCP servers

### 7. romduol-llm-router: Provider Implementations
- [ ] **7.1** Implement `AnthropicProvider` (Claude API):
  - [ ] 7.1.1 Chat completion (sync & streaming)
  - [ ] 7.1.2 Tool calling support
  - [ ] 7.1.3 Token counting (`messages.count_tokens`)
  - [ ] 7.1.4 Model listing
- [ ] **7.2** Implement `OpenAIProvider` (OpenAI API):
  - [ ] 7.2.1 Chat completion (sync & streaming)
  - [ ] 7.2.2 Tool/function calling
  - [ ] 7.2.3 Token counting
  - [ ] 7.2.4 Model listing
- [ ] **7.3** Implement `OllamaProvider` (local models):
  - [ ] 7.3.1 Chat completion (streaming)
  - [ ] 7.3.2 Model listing from `/api/tags`
  - [ ] 7.3.3 Pull model support
- [ ] **7.4** Implement `OpenRouterProvider` (multi-model gateway)
- [ ] **7.5** Implement `GoogleProvider` (Gemini API)
- [ ] **7.6** Add provider factories for dynamic registration
- [ ] **7.7** Implement fallback chain execution with conditions (rate limit, auth, timeout, context length)
- [ ] **7.8** Add request/response logging & cost tracking (usage → activity_log)
- [ ] **7.9** Write provider contract tests (mock HTTP servers)

### 8. romduol-skills: Skill Execution Engine
- [ ] **8.1** Complete `SkillParser::parse()`:
  - [ ] 8.1.1 YAML frontmatter extraction
  - [ ] 8.1.2 Markdown step parsing (```skill blocks or similar)
  - [ ] 8.1.3 Argument validation against schema
- [ ] **8.2** Implement `SkillExecutor`:
  - [ ] 8.2.1 Step-by-step execution with state machine
  - [ ] 8.2.2 Variable interpolation in prompts/commands
  - [ ] 8.2.3 Conditional branching (`SkillCondition::Expression`)
  - [ ] 8.2.4 Loop iteration over lists
  - [ ] 8.2.5 Sub-skill invocation
  - [ ] 8.2.6 MCP tool calls from skills
  - [ ] 8.2.7 User confirmation prompts (async wait)
- [ ] **8.3** Add sandbox enforcement for skill steps (reuse tool-executor sandbox)
- [ ] **8.4** Persist `SkillInvocation` to DB with step-level progress
- [ ] **8.5** Implement trigger evaluation (keyword, file event, selection, tool hook, schedule)
- [ ] **8.6** Write skill execution tests with sample SKILL.md files

### 9. romduol-core: Complete IPC Handlers & Binary Polish
- [ ] **9.1** Implement all IPC request handlers in `IpcHandlerImpl`:
  - [ ] 9.1.1 `session.create` → AgentHost.create_session (with DB persistence)
  - [ ] 9.1.2 `session.list` → AgentHost.list_sessions
  - [ ] 9.1.3 `session.get` → AgentHost.get_session
  - [ ] 9.1.4 `session.delete` → soft delete in DB
  - [ ] 9.1.5 `session.fork` → create branch
  - [ ] 9.1.6 `message.send` → streaming LLM chat with tool loop
  - [ ] 9.1.7 `tool.execute` → ToolExecutor.execute_call
  - [ ] 9.1.8 `mcp.connect` → McpGateway.connect
  - [ ] 9.1.9 `mcp.disconnect` → McpGateway.disconnect
  - [ ] 9.1.10 `mcp.list_tools` → McpGateway.list_tools
  - [ ] 9.1.11 `mcp.call_tool` → McpGateway.call_tool
  - [ ] 9.1.12 `skill.discover` → SkillParser.discover
  - [ ] 9.1.13 `skill.invoke` → SkillExecutor.execute
  - [ ] 9.1.14 `provider.list` → LlmRouter.list_providers
  - [ ] 9.1.15 `model.list` → LlmRouter.list_models
  - [ ] 9.1.16 `config.get/set` → AppSettings
- [ ] **9.2** Implement notification handlers:
  - [ ] 9.2.1 `session.heartbeat` → update last_activity
  - [ ] 9.2.2 `session.close` → graceful shutdown
  - [ ] 9.2.3 `file.changed` → trigger skill file events
- [ ] **9.3** Wire up all services in `serve()`: DB, AgentHost, LlmRouter, ToolExecutor, McpGateway, SkillParser
- [ ] **9.4** Load persisted sessions, providers, models, MCP servers on startup
- [ ] **9.5** Add graceful shutdown (flush DB, close MCP connections, save session state)
- [ ] **9.6** Implement `InitDb` CLI command (run migrations)
- [ ] **9.7** Implement `TestProvider` CLI command
- [ ] **9.8** Add structured logging (tracing) with request IDs
- [ ] **9.9** Write end-to-end integration tests (spawn sidecar, send JSON-RPC, verify responses)

### 10. Cross-Cutting Concerns
- [ ] **10.1** Error handling: unify `RomduolError`, `LLMError`, `anyhow::Error` conversions
- [ ] **10.2** Add `tracing` spans for all async operations (DB, IPC, LLM, tools)
- [ ] **10.3** Implement configuration loading (TOML file + env vars + CLI args)
- [ ] **10.4** Add API key encryption (ring/AEAD) for provider configs
- [ ] **10.5** Add health check endpoint (for workbench liveness probe)
- [ ] **10.6** Benchmark: IPC latency, DB query perf, token counting speed
- [ ] **10.7** Fuzz test JSON-RPC parser with malformed inputs
- [ ] **10.8** Document all public APIs with rustdoc

### 11. Testing & CI
- [ ] **11.1** Add `cargo test --workspace` to CI
- [ ] **11.2** Add `cargo clippy --workspace -- -D warnings` to CI
- [ ] **11.3** Add `cargo fmt --check` to CI
- [ ] **11.4** Add `cargo audit` for vulnerabilities
- [ ] **11.5** Add integration test suite (spawn sidecar, JSON-RPC protocol tests)
- [ ] **11.6** Add property-based tests for context window strategies
- [ ] **11.7** Add load test: concurrent sessions, message throughput

---

## Dependency Graph (Implementation Order)

```
romduol-types (done)
    │
    ├── romduol-ipc (2.1-2.7) ◄── JSON-RPC codec
    │
    ├── romduol-store (3.1-3.8) ◄── Persistence layer
    │
    ├── romduol-tool-executor (5.1-5.6) ◄── Tools (independent)
    │
    ├── romduol-mcp-gateway (6.1-6.9) ──► needs romduol-tool-executor for MCP tools
    │
    ├── romduol-llm-router (7.1-7.9) ◄── Providers (independent)
    │
    ├── romduol-skills (8.1-8.6) ──► needs romduol-tool-executor, romduol-mcp-gateway
    │
    ├── romduol-agent-host (4.1-4.9) ──► needs romduol-store, romduol-llm-router, romduol-tool-executor, romduol-mcp-gateway, romduol-skills
    │
    └── romduol-core (9.1-9.9) ◄── Binary: needs ALL crates
```

**Recommended Implementation Sequence:**
1. **Week 1**: romduol-ipc (2), romduol-store (3) - Foundation
2. **Week 2**: romduol-tool-executor (5), romduol-llm-router (7) - Core services
3. **Week 3**: romduol-mcp-gateway (6), romduol-skills (8) - Extended services
4. **Week 4**: romduol-agent-host (4), romduol-core (9) - Integration
5. **Week 5**: Cross-cutting (10), Testing & CI (11), Documentation

---

## Success Criteria

- [ ] `cargo build --release --bin romduol-sidecar` succeeds
- [ ] `romduol-sidecar serve` starts, accepts JSON-RPC on stdio
- [ ] Full session lifecycle: create → send message → receive streaming response → tool call → result
- [ ] MCP server connection works (stdio + SSE)
- [ ] Skill discovery + execution works
- [ ] Provider fallback chain works (simulated failures)
- [ ] All tests pass: `cargo test --workspace`
- [ ] No clippy warnings: `cargo clippy --workspace -- -D warnings`
- [ ] Code formatted: `cargo fmt --check`

---

## Notes

- The workspace currently has **9 crates** (romduol-llm-router is the 9th), not 8 as originally specified
- Migrations exist in two locations - consolidate to `crates/romduol-store/migrations/`
- JSON-RPC codec is split between `romduol-types` (types) and `romduol-ipc` (transport/framing)
- ADR documents should be created in `docs/adr/` directory
- Consider extracting `romduol-core` binary to a separate `romduol-sidecar` crate for cleaner separation