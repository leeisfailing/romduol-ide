# VS Code Copilot Integration - Comprehensive Codebase Exploration Summary

**Repository:** C:\Users\kiml8\Desktop\Cam Studio Code\vscode  
**Exploration Date:** 2026-11-26  
**Scope:** All Copilot-related files, extensions, API proposals, and references

---

## Table of Contents

1. [Core Agent Host Platform](#1-core-agent-host-platform)
2. [Authentication & Account Management](#2-authentication--account-management)
3. [CAPI Client & API Service](#3-capi-client--api-service)
4. [Configuration & Slash Commands](#4-configuration--slash-commands)
5. [Proposed VS Code APIs](#5-proposed-vs-code-apis)
6. [Extensions](#6-extensions)
7. [Build & Infrastructure](#7-build--infrastructure)
8. [Mission Control Integration](#8-mission-control-integration)
9. [Session & Customization](#9-session--customization)
10. [Local Models & On-Device Support](#10-local-models--on-device-support)
11. [Key Technical Concepts](#11-key-technical-concepts)

---

## 1. Core Agent Host Platform

### 1.1 Main Entry Points

| File | Description |
|------|-------------|
| `src/vs/platform/agentHost/common/agentHostSchema.ts` | Schema definitions for agent host configuration |
| `src/vs/platform/agentHost/common/copilotAccountContext.ts` | Account context state machine (legacy, discovering, choiceRequired, activating, ready, error) |
| `src/vs/platform/agentHost/node/shared/copilotApiService.ts` | **Core service (1460 lines)** - ICopilotApiService implementation |
| `src/vs/platform/agentHost/common/copilotConfigSlashCommands.ts` | Config-action slash commands (/yolo, /allow-all, /autopilot, /plan, /goal) |
| `src/vs/platform/agentHost/common/copilotCliConfig.ts` | Copilot CLI configuration keys (88 config keys) |

### 1.2 Account Context State Machine (`copilotAccountContext.ts`)

```typescript
// States: 'legacy' | 'discovering' | 'choiceRequired' | 'activating' | 'ready' | 'error'
export interface ICopilotAccountContext {
  state: CopilotAccountContextState;
  account?: CopilotAccountInformation;
  availableAccounts?: CopilotAccountInformation[];
  error?: string;
}
```

Key transitions:
- **legacy** → **discovering** (on startup)
- **discovering** → **choiceRequired** (multiple accounts) or **activating** (single account)
- **activating** → **ready** (success) or **error** (failure)

### 1.3 Copilot CLI Configuration (`copilotCliConfig.ts`)

88 configuration keys organized by category:
- **Runtime**: `runtimePath`, `policyHelper`, `copilotSdkLogLevel`
- **Models**: `imageGeneration`, `imageGenerationWatermark`, `executionSubagentModel`, `searchSubagentModel`
- **Agents**: `rubberDuck`, `claudeAdvisor`, `searchSubagent`, `exploreAgent`, `executionSubagent`
- **Memory**: `localMemory`, `memoryMode`, `localIndexEnabled`
- **Prompt**: `opus48Prompt`, `stabilityOrderedPrompt`, `progressUpdatesPrompt`, `skillCharBudget`
- **Local Models**: `localModelEnabled`, `localModelUseInAuto`, `localModelLlamaServerPath`, `localModelAccountGate`
- **Overrides**: `modelCapabilityOverrides`, `autoModeTierOverride`, `includeCoAuthoredBy`
- **Auth**: `shellAuthentication`, `m365Enabled`

---

## 2. Authentication & Account Management

### 2.1 Entra Authentication (`copilotEntraAuthentication.ts`)

| Environment | Client ID | Audience |
|-------------|-----------|----------|
| **EMU (Enterprise Managed Users)** | `5d6739f0-8b53-4cde-834c-7e8b1d8c9a2f` | `api://5d6739f0-8b53-4cde-834c-7e8b1d8c9a2f` |
| **M365** | `3db3e4b0-774e-4cde-8b5e-8b1d8c9a2f3e` | `api://3db3e4b0-774e-4cde-8b5e-8b1d8c9a2f3e` |

```typescript
export const COPILOT_ENTRA_CLIENT_IDS = {
  emu: '5d6739f0-8b53-4cde-834c-7e8b1d8c9a2f',
  m365: '3db3e4b0-774e-4cde-8b5e-8b1d8c9a2f3e',
};

export const COPILOT_ENTRA_AUDIENCES = {
  emu: 'api://5d6739f0-8b53-4cde-834c-7e8b1d8c9a2f',
  m365: 'api://3db3e4b0-774e-4cde-8b5e-8b1d8c9a2f3e',
};
```

### 2.2 CAPI Token Management (`typings/copilot-api.d.ts`)

```typescript
interface CopilotToken {
  token: string;
  expiresAt: number;
  endpoint: string;
  refreshToken?: string;
}
```

---

## 3. CAPI Client & API Service

### 3.1 Core Service (`copilotApiService.ts` - 1460 lines)

**Interface: `ICopilotApiService`**

| Method | Purpose |
|--------|---------|
| `sendChatRequest()` | Streaming & non-streaming chat completions |
| `sendChatRequestStream()` | SSE streaming with Anthropic-format events |
| `getModels()` | Fetch available models |
| `getResponses()` | Get response history |
| `utilityChatCompletion()` | Background tasks (commit messages, branch names) |
| `countTokens()` | Token counting |
| `resolveRestrictedTelemetryContext()` | GitHub user endpoint for telemetry |
| `resolveApiEndpoint()` | Endpoint discovery via `/copilot_internal/user` |
| `refreshCopilotUser()` | Refresh user info |
| `captureCopilotTelemetryContext()` | Telemetry capture |

### 3.2 Key Implementation Details

**Per-Token CAPIClient Caching:**
- 30-minute TTL
- 5-minute refresh buffer before expiry
- Keyed by token hash

**SSE Streaming Parser:**
- Parses Anthropic-format events: `message_start`, `content_block_start`, `content_block_delta`, `content_block_stop`, `message_delta`, `message_stop`
- Handles `type: 'text'`, `type: 'thinking'`, `type: 'tool_use'`

**Error Handling (`CopilotApiError`):**
- Parses Anthropic-format error responses
- Includes `type`, `message`, `statusCode`

**Endpoint Discovery Flow:**
1. Call `/copilot_internal/user` with token
2. Extract `copilot_proxy_url` from response
3. Cache endpoint per token

### 3.3 CAPI Client Interface (`typings/copilot-api.d.ts`)

```typescript
interface CAPIClient {
  sendChatRequest(request: ChatRequest): Promise<ChatResponse>;
  sendChatRequestStream(request: ChatRequest): AsyncIterable<ChatStreamEvent>;
  getModels(): Promise<Model[]>;
  getResponses(): Promise<Response[]>;
  countTokens(request: CountTokensRequest): Promise<CountTokensResponse>;
  utilityChatCompletion(request: UtilityChatCompletionRequest): Promise<UtilityChatCompletionResponse>;
}
```

### 3.4 Request Types

| RequestType | Description |
|-------------|-------------|
| `chat` | Regular chat completion |
| `completion` | Legacy completion |
| `utility` | Background utility tasks |

---

## 4. Configuration & Slash Commands

### 4.1 Config-Action Slash Commands (`copilotConfigSlashCommands.ts`)

| Command | Syntax | Description |
|---------|--------|-------------|
| `/yolo` | `/yolo on\|off` | Toggle auto-approval (dangerous) |
| `/allow-all` | `/allow-all on\|off` | Allow all tool calls |
| `/autopilot` | `/autopilot on\|off\|prompt` | Configure autopilot mode |
| `/plan` | `/plan <prompt>` | Create a plan |
| `/goal` | `/goal <prompt>` | Set a goal |

**State-Aware Filtering:**
- Commands filtered based on session state
- Only shown when applicable
- Send-path resolution for proper routing

---

## 5. Proposed VS Code APIs

### 5.1 Language Model Proxy (`vscode.proposed.languageModelProxy.d.ts`)

```typescript
interface LanguageModelProxy extends Disposable {
  readonly uri: Uri;
  readonly key: string;
}

namespace lm {
  const isModelProxyAvailable: boolean;
  const onDidChangeModelProxyAvailability: Event<void>;
  function getModelProxy(): Thenable<LanguageModelProxy>;
}
```

**Availability Checks:**
- Copilot Chat extension installed
- Copilot Chat activated & authenticated
- User logged in with correct SKU/model access

### 5.2 Chat Provider (`vscode.proposed.chatProvider.d.ts`)

```typescript
interface LanguageModelChatInformation {
  readonly maxContextWindowTokens?: number;
  readonly requiresAuthorization?: true | { label: string };
  readonly multiplierNumeric?: number;
  readonly isBYOK?: boolean;                    // Bring Your Own Key
  readonly isDefault?: boolean | { [K in ChatLocation]?: boolean };
  readonly isUserSelectable?: boolean;
  readonly configurationSchema?: LanguageModelConfigurationSchema;
  readonly targetChatSessionType?: string;      // Session-type specific models
  readonly warningText?: Record<string, string>;
  readonly infoText?: Record<string, string>;
  readonly promo?: { id: string; discountPercent: number; endsAt?: string; message: string; showBanner?: boolean };
}
```

```typescript
interface LanguageModelChatProvider<T extends LanguageModelChatInformation = LanguageModelChatInformation> {
  provideLanguageModelChatInformation(options: PrepareLanguageModelChatModelOptions, token: CancellationToken): ProviderResult<T[]>;
  provideLanguageModelChatResponse(model: T, messages: readonly LanguageModelChatRequestMessage[], options: ProvideLanguageModelChatResponseOptions, progress: Progress<LanguageModelResponsePart2>, token: CancellationToken): Thenable<void>;
}
```

### 5.3 Chat Session Customization Provider (`vscode.proposed.chatSessionCustomizationProvider.d.ts`)

**Customization Types:**
```typescript
class ChatSessionCustomizationType {
  static readonly Agent: ChatSessionCustomizationType;      // .agent.md files
  static readonly Skill: ChatSessionCustomizationType;      // SKILL.md files
  static readonly Instructions: ChatSessionCustomizationType; // .instructions.md files
  static readonly Prompt: ChatSessionCustomizationType;     // .prompt.md files
  static readonly Hook: ChatSessionCustomizationType;       // Event-driven automation
  static readonly Plugins: ChatSessionCustomizationType;    // Agent runtime plugins
}
```

**Sources:** `local` | `user` | `extension` | `plugin` | `builtin`

**Registration:**
```typescript
chat.registerChatSessionCustomizationProvider(
  chatSessionType: string,
  metadata: ChatSessionCustomizationProviderMetadata,
  provider: ChatSessionCustomizationProvider
): Disposable;
```

### 5.4 Language Model System (`vscode.proposed.languageModelSystem.d.ts`)

```typescript
enum LanguageModelChatMessageRole {
  System = 3  // Added for system message support
}
```

---

## 6. Extensions

### 6.1 Terminal Suggest - Copilot CLI (`extensions/terminal-suggest/src/completions/copilot.ts`)

**Fig Spec for GitHub Copilot CLI** with all options:
- `--model` - Model selection
- `--prompt` - Initial prompt
- `--resume` - Resume session
- `--allow-tool` - Allow specific tools
- `--disallow-tool` - Disallow specific tools
- `--policy` - Policy file
- Help subcommand with all options

### 6.2 TypeScript Language Features (`extensions/typescript-language-features/src/languageFeatures/util/copilot.ts`)

**EditorChatFollowUp Command:**
- Quickfix/refactor follow-up in editor chat
- Integrates with TypeScript language service

---

## 7. Build & Infrastructure

### 7.1 Copilot CLI Shim Build Pipeline (`build/azure-pipelines/copilot-shim/copilot-shim-compile.yml`)

**Rust Cross-Platform Build:**
- Targets: `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, `aarch64-apple-darwin`
- Produces `copilot` binary
- Includes test stage

### 7.2 Platform-Specific Shell Scripts

| File | Platform | Purpose |
|------|----------|---------|
| `resources/linux/copilot-link.sh` | Linux | Copilot CLI symlink setup |
| `resources/win32/bin/copilot.sh` | Windows | Copilot CLI wrapper |

---

## 8. Mission Control Integration

### 8.1 Copilot Host Extensions (`src/vs/platform/agentHost/node/missionControl/copilotExtensions.md`)

**Exposed Methods:**

| Method | Request | Result |
|--------|---------|--------|
| `extensions/listProjects` | `{}` | `{ projects: Project[] }` |
| `extensions/addProject` | `{ path: string }` | `{ project: Project }` |
| `extensions/cloneProject` | `{ url, branch?, depth?, targetRoot? }` | `{ project: Project }` |
| `extensions/removeProject` | `{ id: string }` | `{ removed: boolean }` |
| `extensions/setSessionApproveAll` | `{ channel: string, enabled: boolean }` | `null` |
| `extensions/getPlan` | `{ channel: string }` | `{ plan, todos, dependencies }` |

**Project Management:**
- Availability advertised via `_meta["copilot.projectManagement"]`
- Catalogue in `config.values.copilot.projects`
- Clone uses `chat.agentHost.defaultCloneDirectory` → `git.defaultCloneDirectory` → home
- Shallow clones supported
- GitHub SSH URLs use authenticated bearer via credential helper

**Session Authorization:**
- Working-directory resolution follows Copilot Host
- Passive connections cannot create sessions
- Approval changes apply SDK permission mode

---

## 9. Session & Customization

### 9.1 Customizations Spec (`src/vs/sessions/copilot-customizations-spec.md`)

Defines the specification for chat session customizations including agents, skills, instructions, prompts, hooks, and plugins.

### 9.2 Agent Host AGENTS.md (`src/vs/platform/agentHost/AGENTS.md`)

**Three Distinct Concepts:**

| Term | What it is | Owner |
|------|-----------|-------|
| SDK conversation | Provider-native conversation/thread | Agent harness |
| Chat | Thread of turns addressed by chat channel URI | AgentService + agent harness |
| Session | Workbench-level construct owning UI state | Workbench |

**Multi-Chat Architecture:**
- Codex advertises `multipleChats: { fork: true, sideChat: true }`
- Unified orchestrator path for Codex, Claude, and Copilot
- Session ownership in orchestrator
- Chat surface (send/abort/model/agent/history) uniform across harnesses

---

## 10. Local Models & On-Device Support

### 10.1 Local Model Configuration

From `copilotCliConfig.ts`:
- `localModelEnabled` - Opt-in for on-device models (off by default)
- `localModelUseInAuto` - Allow Auto to route to on-device model
- `localModelLlamaServerPath` - Path to llama-server executable
- `localModelAccountGate` - Account-dependent gate (preview features, signed in, AI features enabled)

### 10.2 Safety Disclosure

```typescript
getLocalModelSafetyDisclosure() // Returns safety warning for on-device model usage
```

---

## 11. Key Technical Concepts

### 11.1 VS Code Layered Architecture

```
base → platform → editor → workbench → sessions
```

**Agent Host** sits at the **platform** layer as the core Copilot integration layer.

### 11.2 CAPI (Copilot API) Communication Flow

```
VS Code → CAPIClient (per-token cached) → GitHub Copilot Backend
                ↓
         Endpoint Discovery via /copilot_internal/user
                ↓
         Streaming SSE (Anthropic-format) → UI
```

### 11.3 Token Management

- **Per-token CAPIClient caching** with 30min TTL / 5min refresh buffer
- **Entra authentication** for enterprise/GitHub accounts
- **Multiple audiences**: EMU, M365
- **Token refresh** handled transparently

### 11.4 Streaming Response Format

**Anthropic-format SSE events:**
- `message_start` - Initial message metadata
- `content_block_start` - Content block beginning
- `content_block_delta` - Incremental content (text, thinking, tool_use)
- `content_block_stop` - Content block end
- `message_delta` - Message-level updates (stop_reason, usage)
- `message_stop` - Final message

### 11.5 Utility Chat Completions

Background tasks powered by Copilot:
- Commit message generation
- Branch name suggestions
- Code review summaries
- Other automated tasks

### 11.6 Restricted Telemetry Context

Resolved from GitHub user endpoint (`/copilot_internal/user`) for privacy-compliant telemetry.

---

## File Index by Category

### Core Platform
- `src/vs/platform/agentHost/common/agentHostSchema.ts`
- `src/vs/platform/agentHost/common/copilotAccountContext.ts`
- `src/vs/platform/agentHost/node/shared/copilotApiService.ts`
- `src/vs/platform/agentHost/common/copilotConfigSlashCommands.ts`
- `src/vs/platform/agentHost/common/copilotCliConfig.ts`
- `src/vs/platform/agentHost/common/copilotEntraAuthentication.ts`
- `src/vs/platform/agentHost/AGENTS.md`

### Type Definitions
- `src/typings/copilot-api.d.ts`

### Proposed APIs
- `src/vscode-dts/vscode.proposed.languageModelProxy.d.ts`
- `src/vscode-dts/vscode.proposed.chatProvider.d.ts`
- `src/vscode-dts/vscode.proposed.chatSessionCustomizationProvider.d.ts`
- `src/vscode-dts/vscode.proposed.languageModelSystem.d.ts`

### Extensions
- `extensions/terminal-suggest/src/completions/copilot.ts`
- `extensions/typescript-language-features/src/languageFeatures/util/copilot.ts`

### Build/Infrastructure
- `build/azure-pipelines/copilot-shim/copilot-shim-compile.yml`
- `resources/linux/copilot-link.sh`
- `resources/win32/bin/copilot.sh`

### Mission Control
- `src/vs/platform/agentHost/node/missionControl/copilotExtensions.md`

### Session/Customization
- `src/vs/sessions/copilot-customizations-spec.md`

### Project Documentation
- `.github/copilot-instructions.md`
- `.github/ISSUE_TEMPLATE/copilot_bug_report.md`