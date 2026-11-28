# Romduol IDE - Product Requirements Document

## Vision Statement

Transform the Microsoft VS Code (Code-OSS) repository into a completely independent, Cambodian-branded AI-powered IDE called **Romduol** with two distinct modes:

- **IDE Mode**: VS Code-compatible traditional editing experience
- **Agent Mode**: Cursor-like AI-first development environment

---

## 1. Product Identity

| Attribute | Value |
|-----------|-------|
| **Product Name** | Romduol |
| **Short Name** | Romduol |
| **Application Name** | `romduol` |
| **Data Folder** | `.romduol` |
| **URL Protocol** | `romduol://` |
| **Quality** | `stable` / `insiders` |
| **License** | MIT (inherited from Code-OSS) |
| **Brand Color** | Romduol Gold `#D4A843` / Deep Red `#8B1A1A` |
| **Icon** | Romduol flower (រំដួល) - Cambodia's national flower |

---

## 2. Dual-Mode Architecture

### 2.1 IDE Mode (Default)
- **Experience**: Traditional VS Code-like editor
- **Target Users**: Developers familiar with VS Code workflows
- **Key Features**:
  - Full editor capabilities (multi-cursor, IntelliSense, debugging)
  - Extension marketplace (Open VSX)
  - Git/SCM integration
  - Terminal, search, tasks
  - Settings sync (Romduol cloud or self-hosted)
  - AI assistance available but not dominant

### 2.2 Agent Mode
- **Experience**: Cursor-like AI-first development
- **Target Users**: Developers wanting AI-driven workflows
- **Key Features**:
  - Persistent agent sessions with context
  - Multi-turn conversation history
  - Tool execution (file ops, terminal, search, MCP)
  - Skill system for reusable workflows
  - Inline diffs with accept/reject
  - Background task execution
  - Memory/persistence across sessions

### 2.3 Mode Switching
- **Mechanism**: Command palette → `Romduol: Switch Mode`
- **Persistence**: Mode preference saved per workspace + global
- **Transition**: Seamless (shared editor core, different UI chrome)
- **Visual Indicator**: Mode badge in status bar (🌸 IDE / 🤖 Agent)

---

## 3. AI Agent Engine (Provider-Independent)

### 3.1 Supported Providers (Priority Order)
1. **Anthropic** (Claude Sonnet/Opus/Haiku via API)
2. **OpenAI** (GPT-4o, GPT-4, o1 series)
3. **Google** (Gemini Pro/Flash)
4. **Local/Ollama** (Llama, Qwen, CodeLlama, DeepSeek-Coder)
5. **OpenRouter** (Unified gateway for 100+ models)
6. **Custom** (Provider SDK interface for extensibility)

### 3.2 Core Capabilities
- **Model Selection**: Per-session, per-task, or global default
- **Streaming Responses**: Real-time token streaming
- **Tool Calling**: Structured function calling with JSON schema
- **Context Management**: Automatic context window optimization
- **Multi-modal**: Text + image input support
- **Reasoning**: Support for thinking/CoT models (o1, Claude 3.7+)

### 3.3 Provider Abstraction Layer
```typescript
interface ILLMProvider {
  id: string;
  name: string;
  models: ModelDescriptor[];
  authenticate(): Promise<AuthResult>;
  chat(request: ChatRequest): AsyncIterable<ChatChunk>;
  countTokens(messages: Message[]): Promise<number>;
}
```

---

## 4. MCP (Model Context Protocol) Integration

### 4.1 Architecture
- **Transport**: stdio (local), SSE (remote), WebSocket (gateway)
- **Discovery**: 
  - `mcp.json` in workspace root
  - `~/.romduol/mcp/servers.json` (global)
  - Extension-contributed servers
  - Remote registry (Open VSX-compatible)
- **Sandboxing**: Process isolation via Rust sidecar
- **Gateway**: Romduol Gateway Service (Rust) for remote MCP

### 4.2 Built-in MCP Servers
| Server | Purpose |
|--------|---------|
| `filesystem` | Secure file read/write with allowlists |
| `terminal` | Command execution with approval |
| `git` | Repository operations |
| `search` | Codebase search (ripgrep-backed) |
| `browser` | Web fetch/scrape (optional) |
| `database` | SQL query (read-only by default) |

### 4.3 Security Model
- **Capability-based**: Each server declares required capabilities
- **User Consent**: Per-server, per-session approval
- **Audit Log**: All tool invocations logged
- **Network Policy**: Deny-by-default egress

---

## 5. Skills System (Agent Skills Format Compatible)

### 5.1 Skill Structure
```
.romduol/skills/
├── <skill-name>/
│   ├── SKILL.md          # Manifest (YAML frontmatter + Markdown)
│   ├── scripts/          # Optional automation scripts
│   ├── templates/        # File templates
│   └── prompts/          # Prompt templates
```

### 5.2 SKILL.md Format (Compatible with Agent Skills)
```yaml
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
    description: "Pull request number to review"
  - name: "focus"
    type: "string"
    enum: ["security", "performance", "style", "all"]
    default: "all"
triggers:
  - event: "pull_request.opened"
    conditions: "author != 'dependabot'"
---
```

### 5.3 Built-in Skills (MVP)
| Skill | Description |
|-------|-------------|
| `code-review` | Multi-dimensional code review |
| `generate-tests` | Unit/integration test generation |
| `refactor` | Safe refactoring with verification |
| `commit-message` | Conventional commit generation |
| `debug-assist` | Interactive debugging helper |
| `docs-gen` | Documentation from code |
| `migrate` | Framework/version migration assist |
| `security-audit` | OWASP Top 10 scanning |

### 5.4 Skill Marketplace
- **Source**: Open VSX + Romduol Registry
- **Format**: VSIX-compatible skill packages
- **Discovery**: `Romduol: Browse Skills` command

---

## 6. Extension Marketplace (Open VSX)

### 6.1 Configuration
```json
{
  "extensionsGallery": {
    "serviceUrl": "https://open-vsx.org/vscode/gallery",
    "itemUrl": "https://open-vsx.org/vscode/item",
    "cacheUrl": "https://open-vsx.org/vscode/gallery/-/cache",
    "controlUrl": "",
    "recommendationsUrl": "https://open-vsx.org/api/recommendations"
  }
}
```

### 6.2 Marketplace Features
- **Browse/Search**: Full Open VSX compatibility
- **Install/Update**: VSIX download + verification
- **Recommendations**: ML-based (local, privacy-preserving)
- **Private Registry**: Enterprise self-hosted Open VSX support
- **Built-in Extensions**: Curated Romduol extensions (shipped in bundle)

### 6.3 Extension Compatibility
- **VS Code API**: Full v1.96+ API surface
- **Proposed APIs**: Selective enablement (no Copilot-specific)
- **Themes**: Full TextMate + VS Code theme support
- **Language Servers**: LSP 3.17+ compatible

---

## 7. Copilot Removal - Complete Elimination

### 7.1 Removal Checklist
| Component | Action |
|-----------|--------|
| `product.json` | Remove all `copilot*` fields, `defaultChatAgent` |
| `extensions/copilot/` | Delete entire folder |
| `enabledApiProposals` | Remove 160+ Copilot-specific proposals |
| `chat/` workbench contrib | Replace with Romduol chat |
| `inlineChat/` | Replace with Romduol inline |
| `agentHost/` | Replace with Romduol Agent Host |
| `mcp/copilot*` | Remove Copilot-specific MCP config |
| Marketplace headers | Remove `X-Market-Client-Id: VSCode` |
| Telemetry | Remove Copilot telemetry events |
| Authentication | Remove GitHub/Copilot auth providers |
| Welcome/Walkthrough | Replace with Romduol onboarding |

### 7.2 Replacement Mapping
| Copilot Feature | Romduol Replacement |
|-----------------|---------------------|
| Copilot Chat | Romduol Chat (provider-agnostic) |
| Copilot Inline | Romduol Inline (multi-provider) |
| Copilot Completions | Romduol Completions (local + remote) |
| Copilot Agent | Romduol Agent (session-based) |
| Copilot Skills | Romduol Skills (open format) |
| Copilot MCP | Romduol MCP (standard + gateway) |

---

## 8. Cambodian Romduol Branding

### 8.1 Visual Identity
- **Primary Color**: Romduol Gold `#D4A843`
- **Secondary Color**: Khmer Deep Red `#8B1A1A`
- **Accent**: Silk Silver `#C0C0C0`
- **Background**: Dark `#1E1E1E` / Light `#FDFBF7`
- **Font**: Khmer UI (system) + JetBrains Mono (editor)
- **Icon**: Stylized Romduol flower (5 petals)

### 8.2 Localization
- **Primary**: Khmer (km-KH)
- **Secondary**: English (en-US)
- **RTL Support**: Full (for future Arabic/Hebrew)
- **Number/Date**: Khmer calendar support

### 8.3 Cultural Touches
- **Startup Sound**: Traditional Khmer instrument (optional)
- **Splash Screen**: Angkor Wat silhouette + Romduol flower
- **Empty States**: Khmer proverbs about learning/craft
- **Command Palette**: Khmer command aliases (e.g., `បើក` = Open)

---

## 9. IDE Mode Interface Specification

### 9.1 Layout (VS Code Parity)
```
┌─────────────────────────────────────────────────────────┐
│ Title Bar (Romduol branding, window controls)           │
├──────────────┬────────────────────────────┬─────────────┤
│ Activity Bar │ Editor Group(s)            │ Side Bar    │
│ (Explorer,   │ - Tabs                     │ (Panel)     │
│  Search,     │ - Split editors            │             │
│  Source      │ - Diff view                │             │
│  Control,    │                            │             │
│  Run,        │                            │             │
│  Extensions, │                            │             │
│  Romduol)    │                            │             │
├──────────────┴────────────────────────────┴─────────────┤
│ Panel (Terminal, Output, Problems, Debug Console)       │
├─────────────────────────────────────────────────────────┤
│ Status Bar (Mode, Git, Language, Encoding, Line/Col)    │
└─────────────────────────────────────────────────────────┘
```

### 9.2 Key Differences from VS Code
- **Activity Bar**: Added "Romduol" (AI) icon as last item
- **Title Bar**: Romduol logo + mode indicator
- **Status Bar**: Mode badge (🌸/🤖), provider status
- **Command Palette**: Romduol commands prefixed `Romduol:`
- **Settings**: `romduol.*` namespace for Romduol-specific

---

## 10. Agent Mode Interface Specification

### 10.1 Layout (Cursor-Inspired)
```
┌─────────────────────────────────────────────────────────┐
│ Title Bar (Session name, Model selector, Mode badge)    │
├──────────────┬────────────────────────────┬─────────────┤
│ Session Bar  │ Editor (Chat + Diffs)      │ Context     │
│ (History,    │ - User/Assistant messages  │ Panel       │
│  New,        │ - Inline diffs             │ - Files     │
│  Branches)   │ - Tool calls/results       │ - Skills    │
│              │ - Accept/Reject buttons    │ - MCP       │
│              │                            │ - Memory    │
├──────────────┴────────────────────────────┴─────────────┤
│ Composer Bar (Multi-line input, @mentions, /commands)   │
└─────────────────────────────────────────────────────────┘
```

### 10.2 Core Components
| Component | Description |
|-----------|-------------|
| **Session Bar** | Persistent session list with branching |
| **Chat View** | Streaming messages, code blocks, diffs |
| **Composer** | Rich input with file/context references |
| **Context Panel** | Attached files, active skills, MCP servers |
| **Diff View** | Side-by-side / unified with accept/reject |
| **Tool Output** | Collapsible terminal/tool result panels |

### 10.3 Agent Mode Shortcuts
| Shortcut | Action |
|----------|--------|
| `Ctrl/Cmd + L` | Focus composer |
| `Ctrl/Cmd + Shift + L` | New session |
| `Ctrl/Cmd + Shift + P` | Command palette (Agent-scoped) |
| `Ctrl/Cmd + Enter` | Send message |
| `Ctrl/Cmd + Shift + Enter` | Send with attachment |
| `Tab` | Accept inline suggestion |
| `Esc` | Reject / cancel |

---

## 11. Security & Reliability Requirements

### 11.1 Security
- **Code Signing**: All binaries signed (Windows: Authenticode, macOS: Developer ID, Linux: GPG)
- **Supply Chain**: SBOM generation, dependency pinning, `pnpm` lockfile integrity
- **Sandbox**: Rust sidecar runs MCP servers in isolated processes
- **Secrets**: Encrypted storage (OS keychain), never in config files
- **Network**: Deny-by-default, explicit allowlist for MCP/Marketplace
- **Telemetry**: Opt-in only, local-first, no PII

### 11.2 Reliability
- **Crash Recovery**: Session auto-save every 30s, crash reporter
- **Updates**: Delta updates, rollback on failure, staged rollout
- **Performance Budgets**: 
  - Cold start < 2.5s
  - Editor ready < 800ms
  - Agent response < 500ms (local), < 2s (remote)
  - Memory < 600MB idle, < 1.5GB active

---

## 12. Performance Requirements

| Metric | Target | Measurement |
|--------|--------|-------------|
| **Cold Start** | < 2.5s | Process launch to editor interactive |
| **Warm Start** | < 800ms | Window restore to interactive |
| **Editor Latency** | < 16ms (60fps) | Keystroke to paint |
| **Search (100k files)** | < 500ms | ripgrep + indexing |
| **Git Status** | < 200ms | Large repo (Linux kernel) |
| **Extension Host** | < 100ms | Activation to ready |
| **Agent First Token** | < 500ms (local) | Streaming start |
| **Memory (Idle)** | < 600MB | Main + renderer + extension host |
| **Memory (Active)** | < 1.5GB | Large workspace + agent session |
| **Binary Size** | < 250MB | Compressed installer |

---

## 13. Platform Support

| Platform | Architectures | Minimum Version |
|----------|---------------|-----------------|
| **Windows** | x64, arm64 | Windows 10 19045+ |
| **macOS** | x64 (Intel), arm64 (Apple Silicon) | macOS 12+ |
| **Linux** | x64, arm64 | glibc 2.28+, GTK 3.24+ |
| **Web** | WASM | Chrome 100+, Firefox 100+, Safari 15+ |

---

## 14. Acceptance Criteria (Phase 0 Complete) ✓

- [x] Architecture document approved (`ARCHITECTURE.md`)
- [x] Technical decisions recorded (ADRs) (`ADRS.md` - 15 decisions)
- [x] Security threat model documented (`SECURITY.md`)
- [x] Marketplace integration plan validated (`MARKETPLACE.md`)
- [x] Performance baselines established (see ARCHITECTURE.md §5)
- [ ] Brand assets created (icon, splash, colors) — see ADR-012
- [ ] Build pipeline configured for Romduol — Phase 1 task
- [ ] Copilot removal scope finalized (see ROADMAP.md §1.2)
- [ ] Rust workspace structure defined (`romduol-core/` workspace - Phase 1)
- [ ] IPC protocol (JSON-RPC 2.0) specified (see ADR-003)
- [ ] Provider trait + registry pattern defined (see ADR-005)
- [ ] MCP sandbox profiles defined (see ADR-011)
- [ ] Skills system format defined (see ADR-007)

---

*Document Version: 1.1*
*Status: Phase 0 Complete — Awaiting Review*  
*Cross-references: ARCHITECTURE.md, SECURITY.md, MARKETPLACE.md, ADRS.md, ROADMAP.md*