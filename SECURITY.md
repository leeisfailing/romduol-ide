# Romduol IDE - Security Architecture & Threat Model

## Overview

This document defines the security architecture, threat model, and security requirements for Romduol IDE - a Cambodian-branded AI-powered IDE with dual modes (IDE Mode + Agent Mode) built on a Rust backend with Electron/TypeScript frontend.

---

## 1. Security Principles

| Principle | Application |
|-----------|-------------|
| **Defense in Depth** | Multiple security layers: sandbox, capability checks, approval flows, audit logging |
| **Least Privilege** | MCP servers, tools, extensions run with minimal required capabilities |
| **Zero Trust** | No implicit trust between components; all IPC authenticated and authorized |
| **Local-First** | User data never leaves machine without explicit consent |
| **Transparency** | All AI actions visible, auditable, and user-controllable |
| **Fail Secure** | Default deny; explicit allow for all privileged operations |

---

## 2. System Trust Boundaries

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                         ROMDUOL TRUST BOUNDARIES                            │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                             │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │                     UNTRUSTED ZONE                                  │   │
│  │  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐              │   │
│  │  │  Extensions  │  │ User Code    │  │ MCP Servers  │              │   │
│  │  │  (VSIX)      │  │ (Workspace)  │  │ (3rd Party)  │              │   │
│  │  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘              │   │
│  │         │                 │                 │                       │   │
│  │         ▼                 ▼                 ▼                       │   │
│  │  ┌─────────────────────────────────────────────────────────────┐   │   │
│  │  │              EXTENSION HOST PROCESS (Sandboxed)             │   │   │
│  │  │  • API Proxy • Permission Checks • Resource Limits          │   │   │
│  │  └─────────────────────────────────────────────────────────────┘   │   │
│  └────────────────────────────────────┬───────────────────────────────┘   │
│                                       │ IPC (JSON-RPC, Capability Checks) │
│                                       ▼                                   │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │                      SEMI-TRUSTED ZONE                              │   │
│  │  ┌──────────────────┐  ┌──────────────────┐                       │   │
│  │  │  RENDERER        │  │  MAIN PROCESS    │                       │   │
│  │  │  (Workbench)     │  │  (Electron)      │                       │   │
│  │  │  • UI            │  │  • Window Mgmt   │                       │   │
│  │  │  • Editor        │  │  • Native APIs   │                       │   │
│  │  │  • Extensions    │  │  • IPC Router    │                       │   │
│  │  │    API Surface   │  │  • Auto-Updater  │                       │   │
│  │  └──────────────────┘  └────────┬─────────┘                       │   │
│  └──────────────────────────────────│────────────────────────────────┘   │
│                                     │ stdio (JSON-RPC)                   │
│                                     ▼                                   │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │                      TRUSTED ZONE                                   │   │
│  │  ┌─────────────────────────────────────────────────────────────┐   │   │
│  │  │                    RUST SIDECAR (romduol-core)              │   │   │
│  │  │  ┌────────────┐ ┌────────────┐ ┌────────────┐             │   │   │
│  │  │  │ Agent Host │ │ MCP        │ │ Tool       │             │   │   │
│  │  │  │            │ │ Gateway    │ │ Executor   │             │   │   │
│  │  │  └────────────┘ └────────────┘ └────────────┘             │   │   │
│  │  │  ┌────────────┐ ┌────────────┐ ┌────────────┐             │   │   │
│  │  │  │ LLM Router │ │ SQLite     │ │ IPC Server │             │   │   │
│  │  │  │            │ │ Store      │ │ (JSON-RPC) │             │   │   │
│  │  │  └────────────┘ └────────────┘ └────────────┘             │   │   │
│  │  └─────────────────────────────────────────────────────────────┘   │   │
│  └─────────────────────────────────────────────────────────────────────┘   │
│                                                                             │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Threat Model (STRIDE)

### 3.1 Asset Inventory

| Asset | Classification | Location |
|-------|----------------|----------|
| User source code | Confidential | Workspace |
| API keys / tokens | Secret | OS Keychain / Encrypted SQLite |
| Conversation history | Private | SQLite (local) |
| Session state | Private | SQLite (local) |
| Installed extensions | Public | `.romduol/extensions/` |
| MCP server configs | Internal | `.romduol/mcp/`, workspace |
| Skill definitions | Public/Private | `.romduol/skills/`, marketplace |
| Telemetry (opt-in) | Anonymous | Local only, user-controlled |

### 3.2 Threat Actors

| Actor | Motivation | Capability |
|-------|------------|------------|
| Malicious extension author | Data exfil, code exec | VSIX publish, API access |
| Compromised MCP server | Lateral movement, data access | Tool invocation, file access |
| Malicious workspace | Prompt injection, tool abuse | File content, git history |
| Network attacker | MITM, credential theft | Local network, public WiFi |
| Insider (supply chain) | Backdoor, telemetry | Build pipeline, dependencies |
| User (accidental) | Data loss, misconfig | Misclick, wrong approval |

### 3.3 STRIDE Analysis

| Threat | Vector | Impact | Likelihood | Mitigation |
|--------|--------|--------|------------|------------|
| **Spoofing** | | | | |
| Fake extension marketplace | DNS hijack, MITM | Install malicious ext | Low | TLS pinning, signature verification |
| Impersonated MCP server | Config tampering | Tool abuse | Medium | Server identity verification, capability checks |
| Spoofed LLM responses | MITM on provider API | Wrong code/actions | Low | TLS, request signing |
| **Tampering** | | | | |
| Workspace file modification | Malicious extension | Code injection | High | File watchers, git integration, approval |
| SQLite database corruption | Compromised tool | Data loss, privilege esc | Medium | WAL mode, integrity checks, backups |
| IPC message injection | Renderer compromise | Arbitrary RPC calls | Medium | Capability tokens, method allowlist |
| Binary modification | Supply chain | Persistent backdoor | Low | Code signing, reproducible builds |
| **Repudiation** | | | | |
| Unaudited tool execution | Missing logs | No accountability | Medium | Comprehensive audit logging |
| Session history deletion | User/attacker | Evidence removal | Low | Append-only logs, backup |
| **Information Disclosure** | | | | |
| API key leakage | Config files, logs | Unauthorized API use | High | OS keychain only, never in config |
| Conversation history exposure | SQLite access | Private code/context | Medium | Encrypted DB, file permissions |
| Workspace data exfiltration | Malicious extension/MCP | IP theft | High | Network deny, allowlists, approval |
| Telemetry PII leakage | Opt-in telemetry | Privacy violation | Low | Local-first, anonymization, user control |
| **Denial of Service** | | | | |
| MCP server resource exhaustion | Malicious server | Sidecar crash | Medium | Resource limits, sandbox, timeouts |
| LLM token flooding | Prompt injection | Cost, latency | Medium | Token limits, context window mgmt |
| Extension host crash | Bad extension | UI freeze | High | Process isolation, restart logic |
| **Elevation of Privilege** | | | | |
| Extension host escape | Vulnerability in API | System access | Medium | Sandbox, capability checks |
| MCP sandbox breakout | Kernel exploit | Host compromise | Low | Multiple sandbox layers, seccomp |
| IPC privilege escalation | Main process bug | Native API access | Medium | Method allowlist, input validation |
| Tool approval bypass | UI spoofing | Unauthorized actions | Medium | Secure attention sequence, non-spoofable UI |

---

## 4. Security Controls by Component

### 4.1 Rust Sidecar (romduol-core) - Highest Trust

#### Process Hardening
```rust
// Applied at startup
#[cfg(target_os = "linux")]
fn harden_process() {
    // Seccomp filter - allow only required syscalls
    let filter = SeccompFilter::new()
        .allow_read_write()
        .allow_network_tcp()  // Only for LLM providers
        .allow_filesystem()   // Only allowed paths
        .allow_process_spawn() // Only for MCP stdio
        .build();
    filter.apply().expect("Seccomp failed");
    
    // Drop privileges
    set_no_new_privs(true);
    
    // Memory protection
    unsafe {
        libc::mprotect(heap_start, heap_size, PROT_READ | PROT_WRITE);
        // Stack canaries, ASLR enabled by default
    }
}
```

#### Capability System
```rust
// Every tool/MCP call requires capability token
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityToken {
    pub subject: Subject,           // Session ID, Tool ID, MCP Server ID
    pub resource: Resource,         // File path, command, network host
    pub actions: Vec<Action>,       // Read, Write, Execute, Network
    pub constraints: Constraints,   // Time, rate, size limits
    pub expires_at: DateTime<Utc>,
    pub signature: Signature,       // Signed by IPC router
}

pub enum Resource {
    FilePath(PathBuf),
    Command(String),
    NetworkHost(String),
    MCPTool(String),
}
```

#### Input Validation
- All IPC messages validated against JSON Schema
- Path traversal prevention (`canonicalize` + allowlist check)
- Command injection prevention (no shell, structured args)
- Size limits on all inputs (max 10MB per message)

### 4.2 MCP Gateway Security

#### Server Sandbox Profiles
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxProfile {
    // Network
    pub allow_network: bool,
    pub allowed_hosts: Vec<String>,      // Exact match or CIDR
    pub deny_hosts: Vec<String>,
    
    // Filesystem
    pub allow_read: Vec<PathBuf>,
    pub allow_write: Vec<PathBuf>,
    pub deny_paths: Vec<PathBuf>,
    
    // Execution
    pub allowed_commands: Vec<String>,   // Basename only
    pub deny_commands: Vec<String>,
    
    // Resources
    pub max_memory_mb: u64,
    pub max_cpu_percent: u8,
    pub max_duration_secs: u64,
    pub max_open_files: u32,
    
    // Platform-specific
    #[cfg(target_os = "linux")]
    pub seccomp_profile: Option<String>,
    #[cfg(target_os = "macos")]
    pub seatbelt_profile: Option<String>,
    #[cfg(target_os = "windows")]
    pub job_object_limits: Option<JobObjectLimits>,
}
```

#### Default Profiles
| Server Type | Network | FS Read | FS Write | Exec | Memory |
|-------------|---------|---------|----------|------|--------|
| `filesystem` | ❌ | Workspace | Workspace (approval) | ❌ | 100MB |
| `terminal` | ❌ | ❌ | ❌ | Allowlist | 50MB |
| `git` | ❌ | Repo | Repo (approval) | `git` only | 50MB |
| `search` | ❌ | Workspace | ❌ | `rg` only | 100MB |
| `browser` | ✅ (allowlist) | ❌ | ❌ | ❌ | 100MB |
| `database` | ❌ (local only) | DB file | ❌ (RO) | ❌ | 50MB |
| **Custom** | User config | User config | User config | User config | User config |

### 4.3 Tool Executor Security

#### Approval Flow
```
User Request → Tool Call → Approval Check → [Auto-allow / Prompt User] → Execute → Audit Log
                     │
                     ▼
            ┌─────────────────┐
            │  Approval Rules │
            │  • Path allowlist│
            │  • Command allowlist│
            │  • Rate limits  │
            │  • User pref    │
            └─────────────────┘
```

#### Auto-Approval Rules (Configurable)
```json
{
  "autoApprove": {
    "read_file": ["**/*.md", "**/*.txt", "**/*.json"],
    "glob": ["**"],
    "grep": ["**"],
    "search": ["**"]
  },
  "requireApproval": {
    "write_file": true,
    "terminal": true,
    "git_push": true,
    "mcp_tool": true
  }
}
```

### 4.4 Extension Security

#### Extension Sandbox
- Runs in separate **Extension Host process** (Node.js)
- Communication via **VS Code Extension API** (proxy through main)
- **No direct Node.js APIs** - only approved extension APIs
- **Permission model**: Extensions declare capabilities in `package.json`
- **Content Security Policy**: No inline scripts, strict CSP

#### Extension Capabilities
```json
{
  "capabilities": {
    "fileSystem": { "read": true, "write": ["workspace"] },
    "terminal": { "execute": false },
    "network": { "request": ["api.anthropic.com", "api.openai.com"] },
    "mcp": { "servers": ["filesystem", "search"] },
    "romduol": { "skills": true, "agentHost": false }
  }
}
```

### 4.5 LLM Router Security

#### Provider Communication
- **TLS 1.3 only** - enforce via `rustls` with system roots
- **Certificate pinning** for known providers (optional, config)
- **Request signing** - HMAC-SHA256 with per-session key
- **No logging of prompts/responses** - only metadata (tokens, latency)

#### Data Handling
```rust
pub struct ProviderConfig {
    pub api_key: SecretString,           // Zeroized on drop
    pub endpoint: Url,                   // Validated allowlist
    pub timeout: Duration,
    pub max_retries: u32,
    pub proxy: Option<Url>,              // For enterprise
    
    // Privacy
    pub log_requests: bool,              // Default: false
    pub log_responses: bool,             // Default: false
    pub anonymize: bool,                 // Default: true
}
```

---

## 5. Data Protection

### 5.1 Encryption at Rest

| Data | Encryption | Key Management |
|------|------------|----------------|
| SQLite database | SQLCipher (AES-256) | PBKDF2 from user passphrase + OS keychain |
| API keys | OS Keychain (Windows: DPAPI, macOS: Keychain, Linux: Secret Service) | Platform native |
| Session exports | Age (X25519+ChaCha20-Poly1305) | User-provided passphrase |
| Backups | Age + user passphrase | User-provided passphrase |

### 5.2 Key Hierarchy
```
Master Key (User Passphrase + OS Keychain)
    │
    ├─▶ Database Encryption Key (per-db, rotated)
    ├─▶ Session Export Key (per-export)
    ├─▶ Backup Key (per-backup)
    └─▶ IPC Session Key (ephemeral, per-sidecar-start)
```

### 5.3 Data Retention

| Data Type | Retention | Deletion |
|-----------|-----------|----------|
| Conversation history | User-configurable (default: 90 days) | Secure delete (overwrite) |
| Tool execution logs | 30 days | Auto-purge |
| Audit logs | 1 year | Archive + encrypt |
| Telemetry (opt-in) | 30 days | Auto-purge |
| Crash reports | 90 days | Auto-purge |
| MCP server logs | Session duration | On disconnect |

---

## 6. Network Security

### 6.1 Network Policy (Default Deny)

```rust
pub struct NetworkPolicy {
    // Default: deny all egress
    pub default_action: Action::Deny,
    
    // Explicit allowlist
    pub allowed_destinations: Vec<NetworkRule>,
}

#[derive(Debug, Clone)]
pub struct NetworkRule {
    pub destination: Destination,    // Domain, IP, CIDR
    pub port: Option<u16>,           // None = all
    pub protocol: Protocol,          // TCP, UDP
    pub purpose: String,             // "anthropic-api", "open-vsx", "mcp-gateway"
    pub process: ProcessIdentity,    // Which component (llm-router, marketplace, mcp)
}
```

### 6.2 Default Allowlist
| Destination | Port | Purpose | Process |
|-------------|------|---------|---------|
| `api.anthropic.com` | 443 | LLM API | llm-router |
| `api.openai.com` | 443 | LLM API | llm-router |
| `generativelanguage.googleapis.com` | 443 | LLM API | llm-router |
| `openrouter.ai` | 443 | LLM API | llm-router |
| `open-vsx.org` | 443 | Marketplace | extension-mgmt |
| `*.ollama.local` | 11434 | Local LLM | llm-router |
| User-configured MCP | User | MCP Gateway | mcp-gateway |

### 6.3 TLS Configuration
- **Minimum TLS 1.2**, prefer 1.3
- **Cipher suites**: TLS_AES_256_GCM_SHA384, TLS_CHACHA20_POLY1305_SHA256
- **Certificate validation**: Full chain + hostname verification
- **OCSP stapling**: Required for production endpoints

---

## 7. Supply Chain Security

### 7.1 Dependency Management

```toml
# Cargo.toml - Pinned versions, no wildcards
[workspace.dependencies]
tokio = "=1.38.0"
sqlx = "=0.7.4"
reqwest = "=0.12.0"
rmcp = "=0.2.1"

# Cargo.lock committed to repo
# Dependabot disabled - manual updates with review
```

### 7.2 Verification Pipeline
```
1. Cargo.lock / pnpm-lock.yaml committed
2. CI: cargo audit / npm audit (fail on high+)
3. CI: cargo deny check (licenses, bans, sources)
4. Build: Reproducible builds (fixed timestamps, sorted inputs)
5. Sign: Code signing (Windows: Authenticode, macOS: Developer ID, Linux: GPG)
6. Publish: SBOM (CycloneDX) + Provenance (SLSA Level 2)
7. Verify: Cosign signature verification on install
```

### 7.3 SBOM Generation
```bash
# Generated at build time
cargo cyclonedx --output-format json > sbom.json
pnpm sbom --format cyclonedx > sbom-frontend.json
# Combined into single SBOM for release
```

---

## 8. Authentication & Authorization

### 8.1 User Authentication
- **No mandatory auth** - fully functional offline
- **Optional cloud sync** - OAuth 2.0 / OIDC (GitHub, Google, Microsoft, custom)
- **Session tokens** - Short-lived (15 min), refresh tokens (30 days)
- **Device authorization** - For headless/CLI use

### 8.2 API Key Management
```
User Input → Encrypt (OS Keychain) → Store Reference Only
                │
                ▼
         Runtime Decrypt → Use in Memory → Zeroize after use
```

### 8.3 IPC Authorization
```rust
// Every IPC method has required capability
#[rpc_method(capability = "agent:session:create")]
async fn create_session(&self, params: CreateSessionParams) -> Result<Session> { ... }

#[rpc_method(capability = "tool:execute", approval = true)]
async fn execute_tool(&self, call: ToolCall) -> Result<ToolResult> { ... }
```

---

## 9. Audit Logging

### 9.1 Log Structure
```json
{
  "timestamp": "2026-01-15T10:30:00Z",
  "level": "INFO",
  "event": "tool.executed",
  "session_id": "uuid",
  "user_id": "local-user",
  "actor": "tool-executor",
  "action": "write_file",
  "resource": "/workspace/src/main.rs",
  "decision": "approved",
  "approval_source": "user_prompt",
  "duration_ms": 45,
  "result": "success",
  "metadata": {
    "bytes_written": 1024,
    "backup_created": true
  }
}
```

### 9.2 Logged Events
| Category | Events |
|----------|--------|
| **Session** | create, fork, branch, delete, export, import |
| **Agent** | message_sent, message_received, tool_called, tool_completed |
| **Tools** | read, write, execute, search, git (with approval decision) |
| **MCP** | server_connect, server_disconnect, tool_call, capability_request |
| **Skills** | install, uninstall, execute, marketplace_search |
| **LLM** | request_start, request_complete, token_usage, provider_fallback |
| **Security** | approval_granted, approval_denied, sandbox_violation, config_change |
| **System** | startup, shutdown, update_check, update_install, crash |

### 9.3 Log Protection
- **Append-only** - SQLite with `PRAGMA journal_mode=WAL`
- **Integrity** - Hash chain (each entry includes prev hash)
- **Rotation** - Daily files, compressed, encrypted
- **Retention** - Configurable (default 1 year)
- **Export** - User can export own logs (GDPR/privacy)

---

## 10. Incident Response

### 10.1 Security Event Classification

| Severity | Criteria | Response Time | Escalation |
|----------|----------|---------------|------------|
| **Critical** | Active exploit, data breach, RCE | < 1 hour | Security team + maintainers |
| **High** | Vulnerability with PoC, privilege escalation | < 4 hours | Security team |
| **Medium** | DoS, info disclosure (limited), bypass | < 24 hours | Maintainers |
| **Low** | Minor issue, defense-in-depth gap | < 1 week | Next release |

### 10.2 Response Procedures
1. **Detect** - Audit log alert, user report, automated scan
2. **Triage** - Classify severity, assess impact
3. **Contain** - Disable affected feature, block network, revoke tokens
4. **Investigate** - Root cause, scope, affected users
5. **Remediate** - Patch, deploy, verify
6. **Communicate** - Security advisory, changelog, user notification
7. **Review** - Post-incident, improve defenses

---

## 11. Compliance & Standards

| Standard | Applicability | Status |
|----------|---------------|--------|
| **OWASP Top 10** | Web/Electron apps | Designed against |
| **OWASP LLM Top 10** | AI features | Designed against |
| **NIST CSF** | Framework alignment | Mapping documented |
| **SOC 2 Type II** | Enterprise readiness | Roadmap (post-v1) |
| **GDPR** | EU users | Privacy by design |
| **CCPA** | California users | Privacy by design |
| **SLSA Level 2** | Supply chain | Build pipeline target |

---

## 12. Security Testing Requirements

### 12.1 Automated (CI)
- `cargo audit` / `npm audit` - Every PR
- `cargo deny` - Licenses, bans, sources - Every PR
- SAST: `cargo clippy`, `typescript-eslint` - Every PR
- Dependency freshness check - Weekly
- Container/SBOM scan - Every release

### 12.2 Manual (Pre-Release)
- Penetration testing - Quarterly
- MCP sandbox escape attempts - Every release
- IPC fuzzing - Every release
- Extension API abuse testing - Every release
- Supply chain attack simulation - Quarterly

### 12.3 Bug Bounty
- **Scope**: romduol-core, IPC, MCP gateway, tool executor
- **Rewards**: Critical $5,000, High $2,000, Medium $500, Low $100
- **Platform**: GitHub Security Advisories / HackerOne (post-v1)

---

## 13. Security Configuration (User-Facing)

```json
{
  "romduol.security": {
    "requireApproval": true,
    "autoApproveRules": { /* ... */ },
    "networkPolicy": "strict",
    "allowedNetworkDestinations": [],
    "mcpSandboxProfile": "strict",
    "encryptDatabase": true,
    "databasePassphrase": null,
    "auditLogRetentionDays": 365,
    "telemetryEnabled": false,
    "crashReportingEnabled": false,
    "autoUpdateChannel": "stable",
    "verifySignatures": true
  }
}
```

---

## 14. Security Checklist (Release Gate)

### Pre-Release (All Must Pass)
- [ ] `cargo audit` - 0 vulnerabilities (high/critical)
- [ ] `npm audit` - 0 vulnerabilities (high/critical)
- [ ] `cargo deny` - No license violations, no banned crates
- [ ] All binaries signed (Windows, macOS, Linux)
- [ ] SBOM generated and published
- [ ] Reproducible build verified
- [ ] Penetration test report reviewed
- [ ] Threat model reviewed for new features
- [ ] Security configuration defaults validated
- [ ] Incident response runbook updated

### Post-Release (Ongoing)
- [ ] Security advisory monitoring (daily)
- [ ] Dependency update cadence (weekly)
- [ ] Log review for anomalies (weekly)
- [ ] Bug bounty triage (weekly)
- [ ] Threat model update (quarterly)

---

*Document Version: 1.0*  
*Status: Phase 0 Complete — Awaiting Review*