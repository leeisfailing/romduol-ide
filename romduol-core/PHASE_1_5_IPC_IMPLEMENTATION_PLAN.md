# Phase 1.5 IPC Layer Implementation Plan

## Overview

This plan covers the implementation of the **IPC Layer (Phase 1.5)** for the Romduol IDE Rust sidecar. The IPC layer enables bidirectional communication between the Electron main process (VS Code workbench) and the Rust sidecar process via stdio using JSON-RPC 2.0 with length-prefixed framing.

**Reference Documents:** ADR-002 (JSON-RPC over stdio), ADR-003 (SQLite persistence), ARCHITECTURE.md §2.2 (IPC protocol specification)

---

## Current State Summary

| Component | Status | Key Gaps |
|-----------|--------|----------|
| `romduol-ipc` Transport | ✅ Complete | Length-prefixed stdio framing implemented |
| `romduol-ipc` MethodRegistry | 🟡 Partial | Handler signature needs BoxFuture fix; typed request/response missing |
| `romduol-ipc` run_loop | 🟡 Partial | Basic loop works; needs notifications, health checks, reconnection |
| `romduol-core` IPC handlers | 🟡 Partial | Most return "Not implemented"; need full method coverage |
| Electron ↔ Sidecar spawning | ❌ Missing | No Electron-side process management code |

---

## Task List

### 1. ADR & Architecture Documentation

#### 1.1 Create ADR-002: JSON-RPC 2.0 over Length-Prefixed Stdio
- [ ] **1.1.1** Document wire format: `[4-byte BE length][JSON-RPC 2.0 payload]`
- [ ] **1.1.2** Define request/response correlation via `id` field (string/number/null)
- [ ] **1.1.3** Define notification format (no `id` field) for server→client streaming
- [ ] **1.1.4** Specify standard error codes (-32700 to -32099) + custom range (-32000 to -32099)
- [ ] **1.1.5** Document framing edge cases: partial reads, oversized frames (>16MB), EOF handling
- [ ] **1.1.6** Place at `docs/adr/002-json-rpc-stdio.md`

#### 1.2 Create ADR-003: SQLite + sqlx Persistence (reference for IPC health checks)
- [ ] **1.2.1** Document UUIDv7 primary keys for all entities
- [ ] **1.2.2** Document connection pooling for concurrent IPC handlers
- [ ] **1.2.3** Place at `docs/adr/003-sqlite-persistence.md`

#### 1.3 Update ARCHITECTURE.md §2.2 (IPC Protocol)
- [ ] **1.3.1** Document Electron ↔ Sidecar process lifecycle
- [ ] **1.3.2** Define method naming convention: `domain.action` (e.g., `session.create`, `message.send`)
- [ ] **1.3.3** Define notification types: `session.heartbeat`, `session.close`, `file.changed`, `stream.chunk`
- [ ] **1.3.4** Document health check protocol: `system.health` request/response
- [ ] **1.3.5** Document reconnection handshake: `system.reconnect` with session resume token

---

### 2. romduol-ipc: Core Transport & Framing Hardening

#### 2.1 Fix MethodRegistry Handler Signature
- [ ] **2.1.1** Change `HandlerFn` from `BoxFuture` to proper `Pin<Box<dyn Future<Output = Result<JsonRpcResponse, RomduolError>> + Send>>`
- [ ] **2.1.2** Add `#[async_trait]` support for handler registration
- [ ] **2.1.3** Add typed handler registration: `register_typed<Req, Resp>(method, handler)` using serde
- [ ] **2.1.4** Add method metadata (description, param schema, return schema) for introspection

#### 2.2 Implement Typed Request/Response Codec
- [ ] **2.2.1** Create `Request<P>` and `Response<R>` wrapper types with `serde::Deserialize`/`Serialize`
- [ ] **2.2.2** Add `MethodRegistry::dispatch_typed` that deserializes params → calls handler → serializes result
- [ ] **2.2.3** Add automatic JSON-RPC error mapping from `RomduolError` to `JsonRpcError`
- [ ] **2.2.4** Support both positional and named parameters per JSON-RPC 2.0 spec

#### 2.3 Complete run_loop with Notification Support
- [ ] **2.3.1** Add `NotificationHandler` type: `Box<dyn Fn(JsonRpcRequest) + Send + Sync>`
- [ ] **2.3.2** Add `MethodRegistry::subscribe_notification(method, handler)` for server-push events
- [ ] **2.3.3** Modify `run_loop_stdio` to spawn notification dispatch tasks (non-blocking)
- [ ] **2.3.4** Add backpressure handling: bounded channel for outgoing notifications
- [ ] **2.3.5** Implement notification acknowledgment (optional `id` for tracking)

#### 2.4 Add Request/Response Correlation & Timeouts
- [ ] **2.4.1** Implement `PendingRequest` tracker with `oneshot::Sender<JsonRpcResponse>`
- [ ] **2.4.2** Add configurable request timeout (default: 30s) with `JsonRpcError::RequestTimeout`
- [ ] **2.4.3** Add request cancellation via `system.cancel` notification with request `id`
- [ ] **2.4.4** Implement in-flight request limit (default: 100) with backpressure

#### 2.5 Implement Health Check Protocol
- [ ] **2.5.1** Add `system.health` method → returns `{ status: "healthy", uptime_ms, version, pid }`
- [ ] **2.5.2** Add `system.ping` method → returns `{ pong: true, timestamp }`
- [ ] **2.5.3** Add periodic health check emission (notification `system.health` every 30s)
- [ ] **2.5.4** Expose health metrics: request latency p50/p99, error rate, active connections

#### 2.6 Implement Reconnection Logic
- [ ] **2.6.1** Define `SessionResumeToken` struct (session_id, branch_id, last_message_id, timestamp)
- [ ] **2.6.2** Add `system.reconnect` method with token → resumes session state from DB
- [ ] **2.6.3** Implement client-side (Electron) reconnection handshake in TypeScript
- [ ] **2.6.4** Add graceful degradation: queue notifications during disconnect, replay on reconnect
- [ ] **2.6.5** Implement exponential backoff for reconnection attempts (max 5 retries, 1s→30s)

#### 2.7 Framing Validation & Robustness
- [ ] **2.7.1** Add max frame size limit (16MB default, configurable)
- [ ] **2.7.2** Handle partial reads: buffer until full frame received
- [ ] **2.7.3** Handle malformed JSON: return parse error (-32700), continue processing
- [ ] **2.7.4** Handle oversized frames: return error (-32000), drain connection
- [ ] **2.7.5** Add CRC32 checksum optional field for integrity validation

#### 2.8 IPC Integration Tests
- [ ] **2.8.1** Test request/response round-trip with typed handlers
- [ ] **2.8.2** Test notification delivery (server→client push)
- [ ] **2.8.3** Test streaming: multiple `stream.chunk` notifications for single request
- [ ] **2.8.4** Test timeout and cancellation
- [ ] **2.8.5** Test health check endpoint
- [ ] **2.8.6** Test reconnection with session resume token
- [ ] **2.8.7** Test framing edge cases (partial, oversized, malformed)
- [ ] **2.8.8** Test concurrent requests (100+ in-flight)

---

### 3. romduol-core: Complete IPC Handler Implementation

#### 3.1 Implement IpcHandler Trait with Full Method Coverage
- [ ] **3.1.1** Define `IpcHandler` trait in `romduol-ipc` with `handle_request` and `handle_notification`
- [ ] **3.1.2** Implement all session methods:
  - [ ] `session.create` → CreateSessionParams → returns SessionId
  - [ ] `session.list` → returns Vec<SessionListItem>
  - [ ] `session.get` → SessionId → returns AgentSession
  - [ ] `session.delete` → SessionId → soft delete
  - [ ] `session.fork` → SessionId + branch_name → returns new BranchId
  - [ ] `session.switch_branch` → SessionId + BranchId → switches active branch
- [ ] **3.1.3** Implement message methods:
  - [ ] `message.send` → SendMessageParams → returns stream of `ChatChunk` notifications
  - [ ] `message.cancel` → MessageId → cancels in-flight generation
  - [ ] `message.regenerate` → MessageId → regenerates from that point
- [ ] **3.1.4** Implement tool methods:
  - [ ] `tool.execute` → ToolCallRequest → returns ToolResult
  - [ ] `tool.list` → returns available tool schemas
  - [ ] `tool.cancel` → CallId → cancels running tool
- [ ] **3.1.5** Implement MCP methods:
  - [ ] `mcp.connect` → McpServerConfig → returns ServerHandle
  - [ ] `mcp.disconnect` → ServerId → graceful disconnect
  - [ ] `mcp.list_tools` → ServerId → returns tool schemas
  - [ ] `mcp.call_tool` → ServerId + ToolCall → returns ToolResult
  - [ ] `mcp.read_resource` → ServerId + URI → returns ResourceContent
  - [ ] `mcp.get_prompt` → ServerId + name + args → returns PromptMessages
- [ ] **3.1.6** Implement skill methods:
  - [ ] `skill.discover` → PathBuf → returns Vec<SkillManifest>
  - [ ] `skill.invoke` → SkillInvocationParams → returns stream of SkillStepResult
  - [ ] `skill.cancel` → InvocationId → cancels running skill
- [ ] **3.1.7** Implement provider/model methods:
  - [ ] `provider.list` → returns Vec<ProviderConfig>
  - [ ] `provider.test` → ProviderId + ModelId + prompt → returns TestResult
  - [ ] `model.list` → ProviderId → returns Vec<ModelDescriptor>
- [ ] **3.1.8** Implement config methods:
  - [ ] `config.get` → key → returns Value
  - [ ] `config.set` → key + value → persists to DB
  - [ ] `config.list` → returns all settings

#### 3.2 Implement Notification Handlers
- [ ] **3.2.1** `session.heartbeat` → updates session last_activity timestamp
- [ ] **3.2.2** `session.close` → graceful session shutdown (save state, close MCP)
- [ ] **3.2.3** `file.changed` → path + content_hash → triggers skill file watchers
- [ ] **3.2.4** `stream.chunk` → emitted by message.send for streaming LLM responses
- [ ] **3.2.5** `tool.progress` → emitted by long-running tools for progress updates
- [ ] **3.2.6** `skill.step` → emitted by skill executor for step-level progress

#### 3.3 Wire Services in serve()
- [ ] **3.3.1** Initialize Database with connection pool
- [ ] **3.3.2** Initialize AgentHost with SessionRepository
- [ ] **3.3.3** Initialize LlmRouter with ProviderFactory (Anthropic, OpenAI, Ollama, etc.)
- [ ] **3.3.4** Initialize ToolExecutor with BuiltinTools + SandboxProfile
- [ ] **3.3.5** Initialize McpGateway with ConnectionPool
- [ ] **3.3.6** Initialize SkillParser + SkillExecutor
- [ ] **3.3.7** Load persisted sessions, providers, models, MCP servers on startup
- [ ] **3.3.8** Start background tasks: session auto-save, health emission, MCP reconnection

#### 3.4 Graceful Shutdown
- [ ] **3.4.1** Handle SIGTERM/SIGINT (Ctrl+C) → initiate shutdown sequence
- [ ] **3.4.2** Stop accepting new requests (drain in-flight with timeout)
- [ ] **3.4.3** Flush session state to DB
- [ ] **3.4.4** Close all MCP connections gracefully
- [ ] **3.4.5** Close database pool
- [ ] **3.4.6** Emit `system.shutdown` notification to client

---

### 4. Electron Main Process: Sidecar Spawning & IPC Client

#### 4.1 Create Electron-Sidecar IPC Client (TypeScript)
- [ ] **4.1.1** Create `packages/romduol-ipc-client/src/IpcClient.ts`
- [ ] **4.1.2** Implement length-prefixed framing (encode/decode)
- [ ] **4.1.3** Implement request/response with Promise-based correlation (Map<id, resolve/reject>)
- [ ] **4.1.4** Implement notification listener (EventEmitter for server-push events)
- [ ] **4.1.5** Add request timeout and cancellation support
- [ ] **4.1.6** Add automatic reconnection with exponential backoff
- [ ] **4.1.7** Add session resume token persistence (localStorage/IndexedDB)

#### 4.2 Implement Sidecar Process Manager
- [ ] **4.2.1** Create `packages/romduol-ipc-client/src/SidecarManager.ts`
- [ ] **4.2.2** Spawn sidecar binary via `child_process.spawn` with stdio pipes
- [ ] **4.2.3** Detect platform-specific binary name (`romduol-sidecar.exe` / `romduol-sidecar`)
- [ ] **4.2.4** Handle process lifecycle: spawn, ready, error, exit, crash
- [ ] **4.2.5** Implement health check polling (`system.ping` every 10s)
- [ ] **4.2.6** Auto-restart on crash (max 3 restarts, then show error)
- [ ] **4.2.7** Capture sidecar stderr/stdout for logging/debugging

#### 4.3 Implement Reconnection Handshake
- [ ] **4.3.1** On disconnect, persist SessionResumeToken for active session
- [ ] **4.3.2** On respawn, send `system.reconnect` with token
- [ ] **4.3.3** Handle reconnection response: resume session or create new
- [ ] **4.3.4** Replay queued notifications during disconnect
- [ ] **4.3.5** Notify UI of reconnection status (connecting, connected, failed)

#### 4.4 TypeScript Type Definitions
- [ ] **4.4.1** Generate TypeScript types from Rust `JsonRpcRequest`/`JsonRpcResponse` (via `ts-rs` or manual)
- [ ] **4.4.2** Define typed method registry: `Methods = { 'session.create': { params: CreateSessionParams, result: string } }`
- [ ] **4.4.3** Add compile-time method validation for `client.request('method', params)`

---

### 5. Cross-Cutting Concerns

#### 5.1 Error Handling & Logging
- [ ] **5.1.1** Unify error types: `RomduolError` → `JsonRpcError` mapping table
- [ ] **5.1.2** Add structured logging with `tracing` + `tracing-subscriber` (JSON format for CI)
- [ ] **5.1.3** Add request ID propagation (generate if missing, log on all spans)
- [ ] **5.1.4** Add IPC-level metrics: latency histogram, error counter, throughput gauge

#### 5.2 Configuration
- [ ] **5.2.1** Add `IpcConfig` struct: max_frame_size, request_timeout, max_in_flight, health_interval
- [ ] **5.2.2** Load from TOML config file + environment variables + CLI args
- [ ] **5.2.3** Expose config via `config.get`/`config.set` IPC methods

#### 5.3 Security
- [ ] **5.3.1** Validate all incoming JSON-RPC: method allowlist, param schema validation
- [ ] **5.3.2** Rate limiting: max requests/second per method
- [ ] **5.3.3** API key encryption at rest (ring/AEAD) for provider configs

---

### 6. Testing & Verification

#### 6.1 Unit Tests (Rust)
- [ ] **6.1.1** `romduol-ipc`: framing encode/decode, MethodRegistry dispatch, notification delivery
- [ ] **6.1.2** `romduol-core`: each IPC handler returns correct response shape

#### 6.2 Integration Tests (Rust)
- [ ] **6.2.1** Spawn sidecar binary, send JSON-RPC via stdin, verify stdout responses
- [ ] **6.2.2** Test full session lifecycle: create → message.send (streaming) → tool.execute → result
- [ ] **6.2.3** Test MCP connection via IPC
- [ ] **6.2.4** Test skill invocation via IPC
- [ ] **6.2.5** Test reconnection: kill sidecar, respawn, resume session

#### 6.3 Electron IPC Client Tests (TypeScript)
- [ ] **6.3.1** Framing encode/decode round-trip
- [ ] **6.3.2** Request/response correlation with concurrent requests
- [ ] **6.3.3** Notification handling (EventEmitter)
- [ ] **6.3.4** Reconnection logic with mocked sidecar process
- [ ] **6.3.5** Health check polling and auto-restart

#### 6.4 End-to-End Tests
- [ ] **6.4.1** Launch Electron app → spawn sidecar → create session → send message → verify streaming response
- [ ] **6.4.2** Simulate sidecar crash → verify auto-restart → verify session resume
- [ ] **6.4.3** Load test: 50 concurrent sessions, 100 messages/sec

---

### 7. CI/CD Integration

#### 7.1 Add to GitHub Actions
- [ ] **7.1.1** Add `cargo test --workspace -- --test ipc_integration` to CI matrix
- [ ] **7.1.2** Add TypeScript tests for `romduol-ipc-client` package
- [ ] **7.1.3** Add E2E test job (requires Electron + sidecar binary)
- [ ] **7.1.4** Publish `romduol-ipc-client` npm package on release

---

## Implementation Priority & Dependencies

```
Phase 1.5 IPC Layer (Week 1-2)
├── 1. Documentation (ADR-002, ADR-003, ARCHITECTURE.md §2.2) → Day 1
├── 2. romduol-ipc hardening (2.1-2.8) → Days 2-4
├── 3. romduol-core handlers (3.1-3.4) → Days 4-7
├── 4. Electron IPC client (4.1-4.4) → Days 5-8 (parallel with 3)
├── 5. Cross-cutting (5.1-5.3) → Days 7-9
├── 6. Testing (6.1-6.4) → Days 8-11
└── 7. CI integration (7.1) → Day 11
```

---

## Success Criteria

| Criterion | Verification |
|-----------|--------------|
| Electron spawns sidecar via stdio | `SidecarManager.spawn()` returns connected IpcClient |
| JSON-RPC 2.0 length-prefixed framing | Integration test: 1000 requests, 0 framing errors |
| Typed request/response with MethodRegistry | All handlers use `register_typed`, compile-time validated |
| Streaming via notifications | `message.send` emits multiple `stream.chunk` notifications |
| Health checks | `system.health` returns status; periodic `system.health` notifications |
| Reconnection logic | Kill sidecar → respawn → `system.reconnect` resumes session |
| All IPC methods implemented | `cargo test --workspace` passes; no "Not implemented" errors |
| TypeScript client type-safe | `client.request('session.create', params)` typed at compile time |
| CI passes on all platforms | Ubuntu, Windows, macOS (Intel + ARM) |

---

## Files to Create/Modify

### New Files
```
docs/adr/002-json-rpc-stdio.md
docs/adr/003-sqlite-persistence.md
crates/romduol-ipc/src/typed.rs          # Typed request/response codec
crates/romduol-ipc/src/health.rs         # Health check implementation
crates/romduol-ipc/src/reconnect.rs      # Reconnection logic
crates/romduol-ipc/src/notification.rs   # Notification handling
crates/romduol-ipc/src/metrics.rs        # IPC metrics
crates/romduol-core/src/handlers/        # Modular IPC handlers
crates/romduol-core/src/handlers/session.rs
crates/romduol-core/src/handlers/message.rs
crates/romduol-core/src/handlers/tool.rs
crates/romduol-core/src/handlers/mcp.rs
crates/romduol-core/src/handlers/skill.rs
crates/romduol-core/src/handlers/provider.rs
crates/romduol-core/src/handlers/config.rs
crates/romduol-core/src/handlers/system.rs
packages/romduol-ipc-client/             # New npm package
  src/IpcClient.ts
  src/SidecarManager.ts
  src/types.ts
  src/framing.ts
  package.json
  tsconfig.json
```

### Modified Files
```
crates/romduol-ipc/src/lib.rs            # Fix MethodRegistry, add notification support
crates/romduol-ipc/Cargo.toml            # Add new dependencies
crates/romduol-core/src/main.rs          # Wire all handlers, graceful shutdown
crates/romduol-core/Cargo.toml           # Add handler modules
ARCHITECTURE.md                          # Update §2.2 IPC protocol
```

---

## Notes

- **ADR-002** and **ADR-003** should be created first as they inform implementation decisions
- The **Electron IPC client** (`romduol-ipc-client`) should be a separate npm package for versioning
- **Reconnection logic** requires coordination between Rust (token issuance) and TypeScript (token persistence)
- **Health checks** serve dual purpose: liveness probe for Electron and observability for debugging
- Consider **`cargo-dist`** for automated binary distribution in future phases
- **Streaming** uses notifications (not responses) to avoid blocking the request/response channel