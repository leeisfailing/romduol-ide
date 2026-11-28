# Romduol IDE - Development Roadmap

## Overview

7-phase development roadmap transforming VS Code (Code-OSS) into Romduol IDE. Each phase has clear milestones, deliverables, and acceptance criteria.

---

## Phase 0: Foundation & Architecture (Weeks 1-2) ✓ COMPLETE

### Goals
- Complete repository audit
- Define architecture, security model, marketplace strategy
- Record technical decisions (ADRs)
- Establish build pipeline for Romduol

### Milestones
| Milestone | Target | Status |
|-----------|--------|--------|
| Repository audit complete | Week 1 | ✓ |
| PRODUCT.md delivered | Week 1 | ✓ |
| ARCHITECTURE.md delivered | Week 1 | ✓ |
| ROADMAP.md delivered | Week 2 | ✓ |
| SECURITY.md delivered | Week 2 | ✓ |
| MARKETPLACE.md delivered | Week 2 | ✓ |
| ADRs recorded | Week 2 | ✓ |
| Brand assets created | Week 2 | ⬜ |
| Build pipeline configured | Week 2 | ⬜ |

### Deliverables
- [x] PRODUCT.md - Product requirements
- [x] ARCHITECTURE.md - System architecture
- [x] ROADMAP.md - This document
- [x] SECURITY.md - Threat model & security requirements
- [x] MARKETPLACE.md - Open VSX integration plan
- [x] ADRS.md - Architecture Decision Records (ADR-001 through ADR-015)
- [ ] Romduol icon, splash screen, color palette
- [ ] Modified gulp build for Romduol product

### Exit Criteria
- All 6 architecture documents approved
- Rust workspace compiles (`cargo build --workspace`)
- Gulp task `package:romduol` produces runnable binary
- CI pipeline passes for Romduol configuration

---

## Phase 1: Core Transformation (Weeks 3-5)

### Goals
- Fork and rebrand VS Code as Romduol
- Complete Copilot removal
- Configure Open VSX marketplace
- Implement Rust workspace + IPC layer

### Workstreams

#### 1.1 Repository Fork & Rebranding
- [ ] Fork `microsoft/vscode` → `romduol/romduol`
- [ ] Apply `product.json` overrides (name, branding, gallery, quality)
- [ ] Update all hardcoded "VS Code", "Code", "Microsoft" references
- [ ] Replace icons, splash screen, license headers
- [ ] Update `package.json` metadata (name, publisher, repository)

#### 1.2 Copilot Removal (Complete)
| Component | Files | Effort |
|-----------|-------|--------|
| `product.json` | Remove `defaultChatAgent`, `copilot*` fields | 1 day |
| `extensions/copilot/` | Delete entire folder (160+ enabledApiProposals) | 1 day |
| `src/vs/workbench/contrib/chat/` | Replace with Romduol chat | 3 days |
| `src/vs/workbench/contrib/inlineChat/` | Replace with Romduol inline | 2 days |
| `src/vs/workbench/services/agentHost/` | Replace with Romduol Agent Host | 3 days |
| `src/vs/workbench/contrib/mcp/` | Remove Copilot-specific config | 1 day |
| Marketplace headers | Remove `X-Market-Client-Id: VSCode` | 1 day |
| Authentication | Remove GitHub/Copilot auth providers | 2 days |
| Telemetry | Remove Copilot telemetry events | 1 day |
| Welcome/Walkthrough | Replace with Romduol onboarding | 2 days |

#### 1.3 Open VSX Marketplace
- [ ] Update `product.json` → `extensionsGallery` config
- [ ] Modify `ExtensionGalleryService` for Open VSX endpoints
- [ ] Implement VSIX download + signature verification
- [ ] Add private registry support (enterprise)
- [ ] Test extension install/update/uninstall flow

#### 1.4 Rust Workspace (romduol-core)
- [ ] Create `romduol-core/` Cargo workspace
- [ ] Implement crates: `romduol-ipc`, `romduol-types`, `romduol-store`
- [ ] JSON-RPC 2.0 codec + router (stdio transport)
- [ ] SQLite migrations + connection pool (sqlx)
- [ ] Build integration: `gulp compile:romduol-core`
- [ ] Package binary into Electron app (`.build/romduol-core`)

#### 1.5 IPC Layer (Main ↔ Rust)
- [ ] Electron main process spawns Rust sidecar (stdio)
- [ ] JSON-RPC framing (length-prefixed)
- [ ] Method registry with typed request/response
- [ ] Streaming support (AsyncIterable → JSON-RPC notifications)
- [ ] Error handling + reconnection logic
- [ ] Health check / readiness protocol

### Milestones
| Milestone | Target |
|-----------|--------|
| Romduol builds from source | Week 3 |
| Copilot fully removed | Week 4 |
| Open VSX marketplace functional | Week 4 |
| Rust workspace compiles | Week 4 |
| IPC layer working (main ↔ rust) | Week 5 |
| `package:romduol` produces installer | Week 5 |

### Exit Criteria
- `gulp package:romduol` → working Romduol installer
- No Copilot references in codebase
- Extensions install from Open VSX
- Rust sidecar starts, responds to health check
- JSON-RPC round-trip < 10ms

---

## Phase 2: Agent Host (Weeks 6-9)

### Goals
- Session management (CRUD, branching, persistence)
- Context window management
- Multi-provider LLM router
- Tool executor (filesystem, terminal, search, git)
- SQLite persistence layer

### Workstreams

#### 2.1 Session Management (`romduol-agent-host`)
- [ ] Session state machine (Created → Loading → Ready → Busy → Done/Error)
- [ ] Session CRUD (create, get, list, delete, fork)
- [ ] Branch management (create, switch, merge, delete)
- [ ] Conversation history persistence
- [ ] Session settings (model, provider, context strategy)
- [ ] Attached files tracking

#### 2.2 Context Window Management
- [ ] Token counting (per-model, tiktoken-rs)
- [ ] Context sections (system, messages, tools, files, skills, memory)
- [ ] Priority-based inclusion
- [ ] Summarization fallback (recursive, map-reduce)
- [ ] Model-specific context limits

#### 2.3 LLM Router (`romduol-llm-router`)
| Provider | Implementation | Auth |
|----------|----------------|------|
| Anthropic | `anthropic-rs` or custom | API Key |
| OpenAI | `openai-rs` or custom | API Key |
| Google | Custom (Gemini API) | API Key / Vertex |
| Ollama | HTTP + streaming | None (local) |
| OpenRouter | HTTP gateway | API Key |
| Custom | Provider trait | Configurable |

- [ ] Provider trait + registry
- [ ] Request routing + fallback chain
- [ ] Streaming response handling (SSE)
- [ ] Token counting + caching
- [ ] Load balancing (round-robin, least-latency)
- [ ] Rate limiting + retry with backoff

#### 2.4 Tool Executor (`romduol-tool-executor`)
| Tool | Implementation | Safety |
|------|----------------|--------|
| `read_file` | Async fs + glob | Path allowlist |
| `write_file` | Atomic write + backup | Path allowlist + approval |
| `glob` | `glob` crate | Path allowlist |
| `grep` | `ripgrep` wrapper | Path allowlist |
| `terminal` | `tokio::process` | Command allowlist + approval |
| `git` | `gix` or `git2` | Repo allowlist |
| `search` | ripgrep + index | Path allowlist |
| `mcp_proxy` | MCP gateway call | Server approval |

- [ ] Tool trait + registry
- [ ] Approval flow (user consent UI)
- [ ] Sandbox execution (per-tool isolation)
- [ ] Timeout + resource limits
- [ ] Structured result format

#### 2.5 Persistence (`romduol-store`)
- [ ] SQLx migrations (sessions, branches, messages, skills, mcp, memory, settings)
- [ ] Connection pool (configured for SQLite WAL mode)
- [ ] Repository pattern for each entity
- [ ] Full-text search on messages (FTS5)
- [ ] Backup/restore utilities
- [ ] Encryption at rest (SQLCipher or application-level)

### Milestones
| Milestone | Target |
|-----------|--------|
| Session CRUD + persistence | Week 6 |
| Context window management | Week 7 |
| LLM router (Anthropic + OpenAI + Ollama) | Week 7 |
| Tool executor (fs, terminal, grep, git) | Week 8 |
| SQLite persistence complete | Week 8 |
| Agent host integration test passing | Week 9 |

### Exit Criteria
- Create session → send message → get streaming response
- Context window respects model limits
- Tool execution with approval flow works
- Sessions persist across restarts
- Branching + forking functional
- All providers return valid responses

---

## Phase 3: MCP Integration (Weeks 10-12)

### Goals
- rmcp-based MCP gateway
- Transport implementations (stdio, SSE, WebSocket)
- Server discovery (workspace, global, extensions, remote)
- Sandbox manager for server isolation
- Built-in MCP servers

### Workstreams

#### 3.1 MCP Gateway (`romduol-mcp-gateway`)
- [ ] rmcp integration (client + server traits)
- [ ] Transport layer abstraction
- [ ] stdio transport (local process spawning)
- [ ] SSE transport (remote HTTP)
- [ ] WebSocket transport (gateway)
- [ ] Connection pooling + health checks

#### 3.2 Server Discovery & Registry
- [ ] `mcp.json` workspace config parser
- [ ] `~/.romduol/mcp/servers.json` global config
- [ ] Extension-contributed servers (contribution point)
- [ ] Remote registry client (Open VSX-compatible)
- [ ] Server capability negotiation

#### 3.3 Sandbox Manager
- [ ] Sandbox profile schema (network, fs, exec, resources)
- [ ] Linux: seccomp + namespaces + cgroups
- [ ] macOS: sandbox-exec + seatbelt
- [ ] Windows: Job Objects + AppContainer
- [ ] Resource limits (memory, CPU, time)
- [ ] Audit logging

#### 3.4 Built-in MCP Servers
| Server | Tools | Transport |
|--------|-------|-----------|
| `filesystem` | read, write, list, glob, grep | stdio |
| `terminal` | execute, list_sessions | stdio |
| `git` | status, diff, log, commit, push | stdio |
| `search` | search, search_files | stdio |
| `browser` | fetch, scrape | stdio (optional) |
| `database` | query (read-only) | stdio |

- [ ] Implement each as Rust binary
- [ ] Declare capabilities in manifest
- [ ] Default sandbox profiles
- [ ] Auto-start on demand

### Milestones
| Milestone | Target |
|-----------|--------|
| MCP gateway + stdio transport | Week 10 |
| SSE + WebSocket transports | Week 10 |
| Server discovery + registry | Week 11 |
| Sandbox manager (Linux/macOS/Win) | Week 11 |
| 4 built-in servers functional | Week 12 |
| Remote MCP server connection | Week 12 |

### Exit Criteria
- `mcp.json` → servers auto-discovered + connected
- stdio/SSE/WS transports work
- Sandbox prevents unauthorized access
- Built-in servers pass integration tests
- Remote gateway connects to external MCP

---

## Phase 4: Skills System (Weeks 13-15)

### Goals
- SKILL.md parser (Agent Skills compatible)
- Skill registry + marketplace integration
- Skill executor (prompt, script, command, composite)
- Built-in skills (8 MVP skills)

### Workstreams

#### 4.1 Skill Manifest & Registry (`romduol-skills`)
- [ ] SKILL.md parser (YAML frontmatter + Markdown body)
- [ ] Agent Skills format compatibility layer
- [ ] Skill registry (discovery, loading, versioning)
- [ ] Dependency resolution (skills depending on skills)
- [ ] Marketplace client (Open VSX skill search)

#### 4.2 Skill Executor
- [ ] Prompt entrypoint (template → LLM)
- [ ] Script entrypoint (bash, python, node, deno)
- [ ] Command entrypoint (structured CLI)
- [ ] Composite entrypoint (multi-step workflows)
- [ ] Parameter validation (JSON Schema)
- [ ] Execution context (session, workspace, files)

#### 4.3 Built-in Skills (MVP)
| Skill | Type | Description |
|-------|------|-------------|
| `code-review` | Prompt + Composite | Multi-dim review (security, perf, style) |
| `generate-tests` | Prompt | Unit/integration test generation |
| `refactor` | Composite | Safe refactoring with verification |
| `commit-message` | Prompt | Conventional commit from diff |
| `debug-assist` | Composite | Interactive debugging helper |
| `docs-gen` | Prompt | Documentation from code |
| `migrate` | Composite | Framework/version migration |
| `security-audit` | Prompt + Tool | OWASP Top 10 scanning |

#### 4.4 Skill Marketplace
- [ ] Open VSX skill search (filter by `skill` category)
- [ ] Skill VSIX packaging format
- [ ] Install/update/uninstall flow
- [ ] Local skill development (watch mode)
- [ ] Skill rating/reviews (local cache)

### Milestones
| Milestone | Target |
|-----------|--------|
| SKILL.md parser + registry | Week 13 |
| Skill executor (4 entrypoints) | Week 13 |
| 4 built-in skills working | Week 14 |
| 4 more built-in skills | Week 14 |
| Marketplace integration | Week 15 |
| Skill development workflow | Week 15 |

### Exit Criteria
- `Romduol: Browse Skills` → lists marketplace skills
- Install skill → appears in `Romduol: Skills` view
- Execute skill → runs with parameters, returns result
- Custom skill in `.romduol/skills/` auto-discovered
- Agent Skills format skills import correctly

---

## Phase 5: Dual-Mode UI (Weeks 16-19)

### Goals
- Mode service + seamless switching
- IDE Mode contributions (Explorer, Search, SCM, Debug, Extensions)
- Agent Mode contributions (SessionBar, ChatView, Composer, ContextPanel)
- Romduol branding throughout

### Workstreams

#### 5.1 Mode Service & Switching
- [ ] `IModeService` with `RomduolMode` enum (IDE | Agent)
- [ ] Persisted preference (global + workspace)
- [ ] Command: `Romduol: Switch Mode`
- [ ] Status bar mode badge (🌸 / 🤖)
- [ ] Smooth transition (view show/hide, no reload)

#### 5.2 IDE Mode Contributions
| View | Status | Notes |
|------|--------|-------|
| Explorer | ✓ (reuse) | Add Romduol branding |
| Search | ✓ (reuse) | ripgrep backend |
| Source Control | ✓ (reuse) | Git + SCM API |
| Run/Debug | ✓ (reuse) | DAP integration |
| Extensions | ✓ (reuse) | Open VSX |
| Terminal | ✓ (reuse) | xterm.js |
| Problems | ✓ (reuse) | Diagnostics |
| Output | ✓ (reuse) | Log channels |
| **Romduol (NEW)** | 🔄 | AI panel for IDE mode |

#### 5.3 Agent Mode Contributions (NEW)
| Component | Description | Effort |
|-----------|-------------|--------|
| **Session Bar** | Persistent session list, new/fork/branch/delete | 3 days |
| **Chat View** | Streaming messages, code blocks, diffs, tool results | 5 days |
| **Composer Bar** | Multi-line input, @files, @skills, /commands, @mcp | 4 days |
| **Context Panel** | Attached files, active skills, MCP servers, memory | 3 days |
| **Diff View** | Side-by-side/unified, accept/reject per-hunk | 4 days |
| **Tool Output Panel** | Collapsible terminal/tool results | 2 days |

#### 5.4 Romduol Branding
- [ ] Icon set (Romduol flower, 5 petals, multiple sizes)
- [ ] Color theme (Dark: `#1E1E1E` + Gold `#D4A843`, Light: `#FDFBF7` + Red `#8B1A1A`)
- [ ] Splash screen (Angkor Wat + Romduol flower)
- [ ] Title bar branding
- [ ] Command palette prefix (`Romduol:`)
- [ ] Settings namespace (`romduol.*`)
- [ ] Khmer localization (km-KH) - primary
- [ ] Empty states with Khmer proverbs

#### 5.5 Keybindings (Agent Mode)
| Shortcut | Action |
|----------|--------|
| `Ctrl/Cmd + L` | Focus composer |
| `Ctrl/Cmd + Shift + L` | New session |
| `Ctrl/Cmd + Enter` | Send message |
| `Ctrl/Cmd + Shift + Enter` | Send with attachment |
| `Tab` | Accept inline suggestion |
| `Esc` | Reject / cancel generation |
| `Ctrl/Cmd + Shift + P` | Command palette (Agent-scoped) |

### Milestones
| Milestone | Target |
|-----------|--------|
| Mode service + switching | Week 16 |
| Agent Mode core views (SessionBar, ChatView) | Week 17 |
| Composer + Context Panel | Week 17 |
| Diff View + Tool Output | Week 18 |
| Full branding + Khmer localization | Week 18 |
| IDE Mode parity verified | Week 19 |
| Agent Mode E2E tests passing | Week 19 |

### Exit Criteria
- Switch modes in < 500ms, no data loss
- Agent Mode: create session → chat → tool → diff → accept
- All IDE Mode views functional
- Branding consistent across all surfaces
- Khmer UI renders correctly
- Keybindings work in both modes

---

## Phase 6: Polish & Release (Weeks 20-24)

### Goals
- Performance optimization
- Security audit
- Cross-platform testing
- Auto-updater
- Documentation
- v1.0 release

### Workstreams

#### 6.1 Performance Optimization
- [ ] Cold start < 2.5s (profile, lazy load, V8 snapshots)
- [ ] Editor ready < 800ms
- [ ] Agent first token < 500ms (local), < 2s (remote)
- [ ] Memory < 600MB idle, < 1.5GB active
- [ ] Binary size < 250MB compressed
- [ ] Search 100k files < 500ms
- [ ] Git status large repo < 200ms

#### 6.2 Security Audit
- [ ] Dependency audit (cargo audit, npm audit)
- [ ] Penetration testing (MCP sandbox, IPC, tool executor)
- [ ] Code signing (Windows Authenticode, macOS Developer ID, Linux GPG)
- [ ] SBOM generation (CycloneDX)
- [ ] Secrets scanning (truffleHog, git-secrets)
- [ ] Threat model validation

#### 6.3 Cross-Platform Testing
| Platform | Architectures | Test Matrix |
|----------|---------------|-------------|
| Windows | x64, arm64 | 10, 11 |
| macOS | x64, arm64 | 12, 13, 14, 15 |
| Linux | x64, arm64 | Ubuntu 22.04+, Fedora 38+, Arch |
| Web | WASM | Chrome, Firefox, Safari |

- [ ] CI matrix for all targets
- [ ] Automated E2E tests (Playwright)
- [ ] Manual smoke tests per platform
- [ ] Accessibility audit (WCAG 2.1 AA)

#### 6.4 Auto-Updater
- [ ] Signed delta updates
- [ ] Staged rollout (1% → 10% → 100%)
- [ ] Rollback on failure
- [ ] Background download + install on restart
- [ ] Channel support (stable, insiders)

#### 6.5 Documentation
- [ ] User guide (IDE Mode, Agent Mode)
- [ ] Skill development guide
- [ ] MCP server development guide
- [ ] Provider configuration guide
- [ ] API reference (TypeScript + Rust)
- [ ] Architecture decision records

#### 6.6 Release Engineering
- [ ] Release checklist
- [ ] Changelog generation
- [ ] GitHub release automation
- [ ] Package publishing (winget, homebrew, snap, flatpak, AUR)
- [ ] Website + download page

### Milestones
| Milestone | Target |
|-----------|--------|
| Performance budgets met | Week 20 |
| Security audit complete | Week 21 |
| Cross-platform CI green | Week 22 |
| Auto-updater functional | Week 22 |
| Documentation complete | Week 23 |
| Release candidates (RC1, RC2) | Week 23 |
| **v1.0 Release** | **Week 24** |

### Exit Criteria (v1.0)
- All performance targets met
- Security audit: 0 critical, 0 high findings
- Installers signed + verified on all platforms
- Auto-updater works end-to-end
- Documentation covers all user workflows
- GitHub release published with artifacts

---

## Resource Estimation

### Team Composition (Recommended)
| Role | Count | Phase Focus |
|------|-------|-------------|
| Rust Engineer | 2 | Phases 1-4 (core, agent, mcp, skills) |
| TypeScript/Electron Engineer | 2 | Phases 1, 5 (workbench, UI, IPC) |
| Full-Stack Engineer | 1 | Phases 2-5 (integration, providers) |
| DevOps/Build Engineer | 1 | Phases 1, 6 (CI, packaging, updates) |
| Security Engineer | 0.5 | Phases 3, 6 (audit, sandbox) |
| Technical Writer | 0.5 | Phase 6 (documentation) |
| QA/Automation | 1 | Phases 4-6 (testing) |
| Designer | 0.5 | Phase 5 (branding, UI) |

### Total Effort: ~24 weeks (6 months) with 7.5 FTE

---

## Risk Register

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| VS Code upstream changes break fork | High | High | Track upstream, cherry-pick selectively, automated rebase testing |
| Rust/Electron IPC instability | Medium | High | Comprehensive integration tests, health checks, graceful degradation |
| MCP sandbox escape | Low | Critical | Multiple sandbox layers, audit, minimal capabilities |
| Provider API changes | Medium | Medium | Adapter pattern, version pinning, fallback providers |
| Open VSX rate limits | Low | Medium | Local caching, private registry fallback |
| Performance regression | Medium | High | CI benchmarks, performance budgets, bisect automation |
| Copilot removal misses references | Medium | High | Automated grep + manual review, CI check for "copilot" strings |

---

## Success Metrics (Post-Launch)

| Metric | Target (30 days) | Target (90 days) |
|--------|------------------|------------------|
| Active installs | 1,000 | 10,000 |
| Daily active users | 200 | 2,000 |
| Agent sessions created | 500 | 5,000 |
| Skills installed | 200 | 2,000 |
| MCP servers configured | 100 | 1,000 |
| Crash-free rate | > 99.5% | > 99.9% |
| Avg session duration | > 15 min | > 30 min |
| NPS | > 30 | > 50 |

---

*Document Version: 1.1*
*Status: Phase 0 Complete — Awaiting Review*  
*Cross-references: ARCHITECTURE.md, SECURITY.md, MARKETPLACE.md, ADRS.md, PRODUCT.md*  
*Next: Phase 1 Core Transformation (Weeks 3-5)*