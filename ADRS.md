# Romduol IDE - Architecture Decision Records (ADRs)

## Overview

This document records key technical decisions made during the Phase 0 architecture planning for Romduol IDE. Each ADR follows the format: **Context → Decision → Consequences**.

---

## ADR-001: Fork Strategy - Hard Fork vs. Soft Fork

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
VS Code (Code-OSS) is a large, actively maintained codebase. We need to transform it into Romduol while maintaining the ability to cherry-pick upstream improvements.

### Decision
**Hard fork with selective upstream tracking.**

1. Fork `microsoft/vscode` → `romduol/romduol` at a specific tag (e.g., `1.96.0`)
2. Apply Romduol transforms via automated scripts (product.json, branding, Romduol removal)
3. Maintain a `upstream/` remote for periodic rebases
4. Use `git rebase --onto` to replay Romduol commits on new upstream tags
5. Automated CI to detect merge conflicts on upstream updates

### Consequences
| Positive | Negative |
|----------|----------|
| Full control over codebase | Ongoing maintenance burden |
| Can remove Romduol completely | Risk of divergence from upstream |
| Custom build pipeline | Rebase conflicts on major VS Code changes |
| Independent release cadence | Must manually port security fixes |

### Mitigation
- Automated weekly upstream sync check
- Maintain `UPSTREAM_CHANGES.md` log
- Critical security patches backported within 48h

---

## ADR-002: Rust Sidecar Architecture - Embedded vs. External Process

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
The AI agent engine, MCP gateway, and tool executor need to run in Rust for performance and safety. Two integration patterns exist.

### Decision
**External sidecar process with stdio JSON-RPC 2.0.**

```
Electron Main Process ←→ stdio (JSON-RPC 2.0) ←→ romduol-core (Rust)
```

### Rationale
| Factor | Embedded (NAPI/NEON) | External Sidecar |
|--------|---------------------|------------------|
| Crash isolation | ❌ Crashes main process | ✅ Isolated |
| Sandbox MCP servers | ❌ Complex | ✅ Native process isolation |
| Hot reload | ❌ Requires rebuild | ✅ Restart sidecar only |
| Debugging | ❌ Mixed stack | ✅ Separate `rust-gdb`/`lldb` |
| Deployment | ✅ Single binary | ⚠️ Two binaries |
| Latency | ✅ In-process | ~1-2ms overhead |

### Consequences
- **Positive**: Strong isolation, independent deployment, Rust-native sandboxing
- **Negative**: IPC complexity, two processes to manage, stdio framing needed
- **Mitigation**: Health checks, auto-restart, structured logging, connection pooling

---

## ADR-003: IPC Protocol - JSON-RPC 2.0 over stdio

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
Need a robust, typed, versioned protocol for Electron ↔ Rust communication.

### Decision
**JSON-RPC 2.0 with length-prefixed framing over stdio.**

```typescript
// Request
{"jsonrpc": "2.0", "id": 1, "method": "session.create", "params": {...}}

// Response
{"jsonrpc": "2.0", "id": 1, "result": {"sessionId": "abc"}}

// Notification (streaming)
{"jsonrpc": "2.0", "method": "session.token", "params": {"token": "hello"}}

// Framing: [4-byte LE length][JSON payload]
```

### Schema Definition
- **Shared types**: `romduol-types` crate → TypeScript via `ts-rs` or manual sync
- **Versioning**: Method names include version `v1/session.create`
- **Errors**: Standard JSON-RPC error codes + custom `-32000` to `-32099`

### Consequences
- **Positive**: Language-agnostic, streaming support, well-specified, tooling exists
- **Negative**: Manual type sync, no built-in schema validation
- **Mitigation**: Codegen from shared OpenAPI spec, integration tests

---

## ADR-004: SQLite Persistence - sqlx with WAL Mode

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
Need embedded, reliable persistence for sessions, messages, skills, MCP config, and memory.

### Decision
**SQLite with `sqlx` crate, WAL mode, connection pool.**

```rust
// romduol-store/Cargo.toml
sqlx = { version = "0.8", features = ["sqlite", "runtime-tokio", "uuid", "chrono", "json"] }
```

### Configuration
```rust
let pool = SqlitePoolOptions::new()
    .max_connections(10)
    .connect_with(
        SqliteConnectOptions::new()
            .filename("~/.romduol/romduol.db")
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(30))
            .pragma("foreign_keys", "ON")
            .pragma("page_size", "4096")
            .pragma("cache_size", "-8192")  // 32MB cache
    )
    .await?;
```

### Consequences
- **Positive**: Zero-config, ACID, WAL for concurrent reads, sqlx compile-time query verification
- **Negative**: Single-writer limitation, no horizontal scaling
- **Mitigation**: Connection pool, read replicas not needed for local IDE use case

---

## ADR-005: LLM Provider Abstraction - Trait-Based Registry

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
Need to support multiple LLM providers (Anthropic, OpenAI, Google, Ollama, OpenRouter, Custom) with unified interface.

### Decision
**Provider trait + dynamic registry with capability-based routing.**

```rust
// romduol-llm-router/src/provider.rs
#[async_trait]
pub trait LLMProvider: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn models(&self) -> &[ModelDescriptor];
    fn capabilities(&self) -> ProviderCapabilities;
    
    async fn authenticate(&self, config: &ProviderConfig) -> Result<AuthResult>;
    async fn chat(&self, req: ChatRequest) -> Result<Box<dyn Stream<Item = ChatChunk>>>;
    async fn count_tokens(&self, messages: &[Message]) -> Result<u32>;
}

// Registry
pub struct ProviderRegistry {
    providers: HashMap<String, Arc<dyn LLMProvider>>,
}
```

### Routing Strategy
1. **Explicit**: User selects model → direct to provider
2. **Capability-based**: Request needs vision → filter providers with `vision: true`
3. **Fallback chain**: Primary → secondary → local (Ollama)
4. **Cost-aware**: Route to cheapest capable model (configurable)

### Consequences
- **Positive**: Extensible, testable, provider-agnostic business logic
- **Negative**: Trait object overhead, async trait complexity
- **Mitigation**: `async-trait` macro, benchmark critical paths

---

## ADR-006: MCP Implementation - rmcp Crate

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
MCP (Model Context Protocol) is core to Agent Mode. Need robust client + server implementation.

### Decision
**Use `rmcp` crate (official Rust MCP SDK) for both client and server.**

```rust
// romduol-mcp-gateway/Cargo.toml
rmcp = { version = "0.2", features = ["server", "client", "transport-stdio", "transport-sse"] }
tokio = { version = "1.40", features = ["full"] }
```

### Architecture
```
romduol-mcp-gateway (Rust)
├── Client: Connects to external MCP servers (stdio/SSE/WS)
├── Server: Exposes built-in servers (filesystem, terminal, git, search)
├── Registry: Discovers servers from mcp.json, global config, extensions
└── Sandbox: Spawns server processes with capability restrictions
```

### Transport Support
| Transport | Use Case | Status |
|-----------|----------|--------|
| stdio | Local built-in servers | ✅ Primary |
| SSE | Remote HTTP MCP servers | ✅ |
| WebSocket | Gateway/proxy scenarios | ✅ |

### Consequences
- **Positive**: Spec-compliant, active maintenance, async/await native
- **Negative**: Young crate, API may evolve
- **Mitigation**: Pin version, integration tests against spec, vendor if needed

---

## ADR-007: Skill System - Agent Skills Format Compatibility

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
Skills are reusable AI workflows. Must be compatible with the emerging "Agent Skills" open format.

### Decision
**Adopt Agent Skills `SKILL.md` format natively; extend with Romduol-specific fields.**

```yaml
# SKILL.md (Agent Skills compatible)
---
name: "code-review"
description: "Automated code review with security focus"
version: "1.0.0"
author: "Romduol Team"
category: "quality"
tags: ["security", "review", "automation"]
arguments:
  - name: "pr_number"
    type: "number"
    required: true
  - name: "focus"
    type: "string"
    enum: ["security", "performance", "style", "all"]
    default: "all"
entrypoint:
  type: "composite"
  steps:
    - skill: "fetch-pr"
    - prompt: "review-prompt"
    - tool: "post-comment"
---
```

### Romduol Extensions (non-breaking)
```yaml
# Romduol-specific fields (ignored by other implementations)
romduol:
  sandbox: "restricted"  # default: "workspace"
  memory:
    - "project-standards"
  mcp_servers:
    - "git"
  icon: "assets/icon.png"
  marketplace:
    publisher: "romduol"
    verified: true
```

### Entrypoint Types
| Type | Description | Implementation |
|------|-------------|----------------|
| `prompt` | LLM prompt template | Handlebars + LLM call |
| `script` | Executable script | bash/python/node/deno |
| `command` | Structured CLI | `clap`-style args → JSON |
| `composite` | Multi-step workflow | DAG executor |

### Consequences
- **Positive**: Interoperable, marketplace-ready, declarative
- **Negative**: Format may evolve, composite execution complexity
- **Mitigation**: Versioned schema, comprehensive test suite

---

## ADR-008: Marketplace - Open VSX with Private Registry Fallback

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
Must replace Microsoft Marketplace with open alternative. Enterprise needs private registry support.

### Decision
**Open VSX as primary, configurable private registry aggregation.**

```json
// product.json
{
  "extensionsGallery": {
    "serviceUrl": "https://open-vsx.org/vscode/gallery",
    "itemUrl": "https://open-vsx.org/vscode/item",
    "cacheUrl": "https://open-vsx.org/vscode/gallery/-/cache",
    "recommendationsUrl": "https://open-vsx.org/api/recommendations"
  }
}
```

### Registry Aggregation
```typescript
interface IRegistryConfig {
    name: string;
    url: string;
    itemUrl: string;
    priority: number;      // Lower = higher priority
    auth?: AuthConfig;
}
```

### Signature Verification
| Source | Verification |
|--------|--------------|
| Open VSX | `.vsixsig` sidecar (Open VSX root cert) |
| Romduol Registry | Embedded signature (Romduol root cert) |
| Private Registry | Configured root cert or TOFU |
| Unsigned | Warning + opt-in install |

### Consequences
- **Positive**: Vendor-neutral, community-driven, enterprise-ready
- **Negative**: Smaller ecosystem than MS Marketplace, rate limits
- **Mitigation**: Local caching, private registry for critical extensions

---

## ADR-009: Romduol Removal - Complete Elimination Strategy

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
Romduol is deeply integrated (160+ enabledApiProposals, chat, inlineChat, agentHost, MCP config, auth, telemetry).

### Decision
**Systematic removal with automated verification.**

### Removal Scope
| Layer | Components | Verification |
|-------|------------|--------------|
| **Product Config** | `product.json` romduol fields, `defaultChatAgent` | Grep for `romduol` |
| **Extensions** | `extensions/romduol/` (entire folder) | `ls extensions/` |
| **API Proposals** | 160+ `enabledApiProposals` entries | `grep enabledApiProposals` |
| **Workbench** | `chat/`, `inlineChat/`, `agentHost/` contribs | Build + test |
| **Marketplace** | `X-Market-Client-Id: VSCode` header | Network intercept |
| **Auth** | GitHub/Romduol providers | Settings UI |
| **Telemetry** | Romduol event names | `grep -r romduol.*telemetry` |
| **Welcome** | Romduol onboarding | Manual verify |

### Replacement Mapping
| Romduol | Romduol |
|---------|---------|
| Romduol Chat | Romduol Chat (multi-provider) |
| Inline Completions | Romduol Inline (local + remote) |
| Agent | Romduol Agent (session-based) |
| Skills | Romduol Skills (open format) |
| MCP | Romduol MCP (standard) |

### Consequences
- **Positive**: Zero Microsoft dependency, full control, privacy
- **Negative**: Large effort, risk of missing references, loss of Romduol-specific UX
- **Mitigation**: Automated grep checks in CI, phased removal with tests

---

## ADR-010: Build System - Gulp + pnpm + Cargo Workspace

**Status**: Accepted  
**Date**: 2026-01-15  
**Deciders**: Architecture Team  

### Context
VS Code uses gulp + pnpm. Need to add Rust compilation and Romduol-specific packaging.

### Decision
**Extend existing gulp build with Rust integration; use Cargo workspace for Rust.**

### Build Flow
```
gulp compile
    ├── TypeScript: gulp compile:typescript (existing)
    ├── Rust:     gulp compile:rust → cargo build --workspace --release
    └── Copy:     gulp copy:romduol-core (binaries → .build/romduol-core/)

gulp package:romduol
    ├── Electron: gulp package:electron (existing, modified product.json)
    ├── Rust:     Embed .build/romduol-core/* in app.asar.unpacked/
    └── Installer: gulp create:installer (NSIS/dmg/deb/rpm)
```

### Cargo Workspace Structure
```toml
# romduol-core/Cargo.toml
[workspace]
resolver = "2"
members = [
    "romduol-ipc",      # JSON-RPC codec, types
    "romduol-types",    # Shared types (serde, ts-rs)
    "romduol-store",    # SQLite persistence
    "romduol-agent-host", # Session, context, LLM router
    "romduol-tool-executor", # Tool implementations
    "romduol-mcp-gateway",   # MCP client/server/gateway
    "romduol-skills",        # Skill parser, executor, registry
    "romduol-core",          # Main binary (entry point)
]
```

### CI Pipeline
```yaml
# .github/workflows/build.yml
jobs:
  build:
    runs-on: ${{ matrix.os }}
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest, macos-latest, macos-latest-arm64]
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: pnpm/action-setup@v3
      - run: pnpm install --frozen-lockfile
      - run: gulp compile:rust
      - run: gulp compile
      - run: gulp test
      - run: gulp package:romduol
```

### Consequences
- **Positive**: Leverages existing VS Code build, single CI pipeline
- **Negative**: Gulp complexity, Rust adds build time
- **Mitigation**: Cache Cargo target, parallel compilation, incremental builds

---

## ADR-011: Sandboxing - Platform-Native Process Isolation

**Status**: Accepted  
**Date**: 2026-01-16  
**Deciders**: Architecture Team  

### Context
MCP servers and tools execute untrusted code. Need strong isolation per-platform.

### Decision
**Platform-native sandboxing via Rust sidecar.**

| Platform | Mechanism | Capabilities |
|----------|-----------|--------------|
| **Linux** | `libseccomp` + namespaces + cgroups v2 | Syscall filter, FS, network, PID, UTS, IPC, user, cgroup |
| **macOS** | `sandbox-exec` (Seatbelt) | FS, network, syscalls, Mach ports |
| **Windows** | Job Objects + AppContainer | Process tree, FS, network, registry, object namespace |

### Profile Schema
```json
{
  "profile": "mcp-server",
  "network": "none",           // none | localhost | allowlist
  "filesystem": [
    { "path": "/workspace", "mode": "read" },
    { "path": "/tmp/mcp-*", "mode": "readwrite" }
  ],
  "execution": {
    "allow": ["bash", "python3", "node"],
    "deny": ["sudo", "docker", "kubectl"]
  },
  "resources": {
    "memory_mb": 512,
    "cpu_percent": 50,
    "timeout_sec": 300
  }
}
```

### Consequences
- **Positive**: Strong isolation, defense-in-depth, audit logging
- **Negative**: Platform-specific code, maintenance burden, some APIs limited
- **Mitigation**: Abstract `Sandbox` trait, comprehensive tests per platform

---

## ADR-012: Branding - Romduol Identity System

**Status**: Accepted  
**Date**: 2026-01-16  
**Deciders**: Architecture Team, Design  

### Context
Complete visual identity overhaul for Cambodian national brand.

### Decision
**Comprehensive brand system applied at build time via product.json + asset replacement.**

### Color Palette
| Role | Dark | Light | Usage |
|------|------|-------|-------|
| **Primary** | `#D4A843` (Romduol Gold) | `#B8860B` | Accent, focus, active |
| **Secondary** | `#8B1A1A` (Khmer Red) | `#8B1A1A` | Danger, alerts, Khmer text |
| **Background** | `#1E1E1E` | `#FDFBF7` | Editor, panels |
| **Surface** | `#252526` | `#FFFFFF` | Sidebars, dialogs |
| **Border** | `#3C3C3C` | `#E0E0E0` | Dividers |
| **Text Primary** | `#D4D4D4` | `#1E1E1E` | Main text |
| **Text Secondary** | `#9C9C9C` | `#666666` | Muted text |

### Assets Required
| Asset | Sizes | Format |
|-------|-------|--------|
| App Icon | 16, 32, 48, 64, 128, 256, 512, 1024 | PNG + ICO + ICNS |
| Splash Screen | 1920x1080, 2880x1800 | PNG |
| Activity Bar Icons | 16x16 (monochrome) | SVG |
| File Icons | 16x16, 32x32 | SVG |

### Khmer Localization
- **Primary locale**: `km-KH`
- **Font**: Khmer UI (system) + Noto Sans Khmer (fallback)
- **Numbers**: Khmer digits (០-៩) option
- **Calendar**: Buddhist Era option

### Consequences
- **Positive**: Distinct identity, cultural relevance, legal clarity
- **Negative**: Design effort, RTL testing, font licensing
- **Mitigation**: Open source fonts, design system documentation

---

## ADR-013: Telemetry - Opt-In, Local-First, Privacy-Preserving

**Status**: Accepted  
**Date**: 2026-01-16  
**Deciders**: Architecture Team, Legal  

### Context
VS Code has extensive telemetry. Romduol must be privacy-first.

### Decision
**Zero telemetry by default. Opt-in only. Local-first analytics.**

### Implementation
```json
// Default settings (telemetry OFF)
{
  "telemetry.telemetryLevel": "off",
  "romduol.telemetry": {
    "enabled": false,
    "localAnalytics": true,
    "crashReports": false,
    "usageStats": false
  }
}
```

### Local Analytics (when enabled)
- Stored in `~/.romduol/analytics.db` (SQLite)
- Never transmitted automatically
- User can export/view/delete
- Events: command usage, extension installs, error counts (no PII)

### Crash Reporting
- Opt-in only
- Minidump + context (no file contents)
- Sent to Romduol Sentry (self-hosted)
- User reviews before send

### Consequences
- **Positive**: Privacy-first, trust-building, GDPR/CCPA compliant
- **Negative**: Less product insight, no auto-crash aggregation
- **Mitigation**: Opt-in prompts after crashes, community feedback channels

---

## ADR-014: Settings Sync - Romduol Cloud + Self-Hosted

**Status**: Accepted  
**Date**: 2026-01-16  
**Deciders**: Architecture Team  

### Context
VS Code uses Microsoft/GitHub sync. Need independent solution.

### Decision
**Romduol Settings Sync Service (optional) + self-hosted option.**

### Architecture
```
┌─────────────────┐     HTTPS/WS      ┌──────────────────┐
│  Romduol IDE    │ ←──────────────→  │  Sync Server     │
│  (Client)       │   Encrypted blob  │  (Rust + SQLite) │
└─────────────────┘                   └──────────────────┘
                                              │
                                              ▼
                                    ┌──────────────────┐
                                    │  PostgreSQL      │
                                    │  (encrypted)     │
                                    └──────────────────┘
```

### Data Model
```rust
struct SyncPayload {
    version: u32,
    machine_id: String,           // Hashed
    settings: HashMap<String, Value>,
    keybindings: Vec<Keybinding>,
    snippets: HashMap<String, Snippet>,
    extensions: Vec<ExtensionRef>, // IDs only
    global_state: HashMap<String, Value>,
    updated_at: DateTime<Utc>,
}
```

### Encryption
- **Client-side**: AES-256-GCM with user passphrase-derived key
- **Server**: Never sees plaintext
- **Key rotation**: On passphrase change

### Self-Hosted
- Docker image: `romduol/sync-server:latest`
- Config: `SYNC_DB_URL`, `SYNC_PORT`, `SYNC_TLS_CERT`
- Compatible with client via `romduol.sync.serverUrl` setting

### Consequences
- **Positive**: User owns data, enterprise deployable, no vendor lock-in
- **Negative**: Infrastructure cost, sync server maintenance
- **Mitigation**: Simple SQLite backend, minimal dependencies

---

## ADR-015: Web Version - WASM Architecture

**Status**: Accepted  
**Date**: 2026-01-16  
**Deciders**: Architecture Team  

### Context
VS Code has `vscode.dev` web version. Romduol should support web for accessibility.

### Decision
**WASM build for editor core; Agent Mode requires native (Rust sidecar).**

### Architecture
| Component | Web (WASM) | Native |
|-----------|------------|--------|
| Editor (Monaco) | ✅ Full | ✅ Full |
| Extensions | ⚠️ WASM-compatible only | ✅ Full |
| Terminal | ✅ xterm.js + WASI | ✅ Native pty |
| Git | ✅ isomorphic-git | ✅ Native git |
| Search | ✅ WASM ripgrep | ✅ Native rg |
| **Agent Mode** | ❌ (no Rust sidecar) | ✅ Full |
| MCP | ❌ (no process spawn) | ✅ Full |
| Skills | ✅ Prompt-only skills | ✅ Full |

### Implementation
- `gulp compile:web` → `wasm-pack` for Rust crates (where possible)
- TypeScript services → same codebase
- Feature flag: `romduol.capabilities.agentMode = false` on web

### Consequences
- **Positive**: Broad accessibility, zero-install trial
- **Negative**: Feature gap (Agent Mode), WASM complexity, performance
- **Mitigation**: Clear UI distinction, progressive enhancement

---

## Summary: Decision Matrix

| ADR | Decision | Impact | Reversibility |
|-----|----------|--------|---------------|
| 001 | Hard fork | High | Difficult |
| 002 | External Rust sidecar | High | Moderate |
| 003 | JSON-RPC 2.0 stdio | High | Moderate |
| 004 | SQLite + sqlx + WAL | Medium | Easy |
| 005 | Provider trait registry | Medium | Easy |
| 006 | rmcp for MCP | High | Difficult |
| 007 | Agent Skills format | Medium | Easy |
| 008 | Open VSX + private registry | Medium | Easy |
| 009 | Complete Romduol removal | High | Difficult |
| 010 | Gulp + Cargo workspace | Medium | Moderate |
| 011 | Platform-native sandbox | High | Difficult |
| 012 | Romduol brand system | Low | Easy |
| 013 | Opt-in local-first telemetry | Low | Easy |
| 014 | Romduol sync + self-hosted | Medium | Moderate |
| 015 | Web = Editor only | Medium | Moderate |

---

## Cross-References

- `ARCHITECTURE.md` Section 14 - Lists 10 summary ADRs (now expanded in this document)
- `PRODUCT.md` Section 14 - Acceptance criteria reference
- `ROADMAP.md` Phase 0 Milestone - "ADRs recorded" task
- `SECURITY.md` Section 4 - References ADR-011 (sandbox) and ADR-013 (telemetry)
- `MARKETPLACE.md` Section 6 - References ADR-008 (Open VSX)

---

*Document Version: 1.0*  
*Status: Phase 0 Complete — Awaiting Review*