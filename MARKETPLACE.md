# Romduol IDE - Marketplace Integration Strategy

## Overview

This document details the Open VSX marketplace integration for Romduol IDE, including private registry support, extension compatibility, skill marketplace, and enterprise features.

---

## 1. Open VSX Integration

### 1.1 Configuration (product.json)

```json
{
  "extensionsGallery": {
    "serviceUrl": "https://open-vsx.org/vscode/gallery",
    "itemUrl": "https://open-vsx.org/vscode/item",
    "cacheUrl": "https://open-vsx.org/vscode/gallery/-/cache",
    "controlUrl": "",
    "recommendationsUrl": "https://open-vsx.org/api/recommendations",
    "publisherUrl": "https://open-vsx.org/vscode/publisher"
  }
}
```

### 1.2 API Endpoints Mapping

| VS Code Original | Open VSX Equivalent | Purpose |
|-----------------|---------------------|---------|
| `gallery/vscode/extension` | `vscode/gallery/extension` | Extension metadata |
| `gallery/vscode/item` | `vscode/item` | Extension details page |
| `gallery/vscode/-/cache` | `vscode/gallery/-/cache` | Search index cache |
| `gallery/vscode/extensionquery` | `vscode/gallery/extensionquery` | Search/query |
| `api/recommendations` | `api/recommendations` | ML recommendations |
| `vscode/publisher` | `vscode/publisher` | Publisher profile |

### 1.3 Gallery Service Implementation

```typescript
// src/vs/platform/extensionManagement/common/extensionGalleryService.ts
export class RomduolExtensionGalleryService implements IExtensionGalleryService {
    private readonly galleryUrl: string;
    private readonly itemUrl: string;
    private readonly cacheUrl: string;
    
    constructor(@IProductService productService: IProductService) {
        const gallery = productService.extensionsGallery;
        this.galleryUrl = gallery?.serviceUrl || 'https://open-vsx.org/vscode/gallery';
        this.itemUrl = gallery?.itemUrl || 'https://open-vsx.org/vscode/item';
        this.cacheUrl = gallery?.cacheUrl || 'https://open-vsx.org/vscode/gallery/-/cache';
    }
    
    async query(filters: ExtensionQueryFilter[]): Promise<IGalleryExtension[]> {
        const response = await this.request<ExtensionQueryResult>('POST', 'extensionquery', {
            filters,
            assetTypes: ['icon', 'license', 'details', 'versions', 'metadata'],
            flags: 0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x80 | 0x100
        });
        return response.results[0].extensions;
    }
    
    async download(extension: IGalleryExtension): Promise<VSIX> {
        // Download from itemUrl with signature verification
        const url = `${this.itemUrl}/${extension.publisher}/${extension.name}/${extension.version}/vspackage`;
        return this.downloadWithVerification(url, extension);
    }
}
```

---

## 2. VSIX Download & Verification

### 2.1 Download Flow

```
User: "Install Extension" 
    │
    ▼
Gallery Service → Query Open VSX → Return Extension Metadata
    │
    ▼
User Selects Version
    │
    ▼
Download VSIX from: https://open-vsx.org/vscode/item/{publisher}/{name}/{version}/vspackage
    │
    ▼
Verify Signature (if available)
    │
    ├── Valid → Install
    ├── Invalid → Block + Alert
    └── No Signature → Warn + Optional Install
    │
    ▼
Extract to ~/.romduol/extensions/{publisher}.{name}-{version}/
    │
    ▼
Register in Extension Management
```

### 2.2 Signature Verification

```typescript
// src/vs/platform/extensionManagement/common/vsixVerifier.ts
export interface VSIXSignature {
    algorithm: 'sha256' | 'sha512';
    signature: string;          // Base64
    certificate: string;        // PEM format
    timestamp: number;
}

export class VSIXVerifier {
    private readonly trustedRoots: X509Certificate[];  // Open VSX + Romduol roots
    
    async verify(vsixPath: string, metadata: IGalleryExtension): Promise<VerificationResult> {
        // 1. Check for .vsixsig sidecar (Open VSX)
        const sigPath = `${vsixPath}.vsixsig`;
        if (await this.fileExists(sigPath)) {
            const signature = await this.parseSignature(sigPath);
            return this.verifySignature(vsixPath, signature, metadata);
        }
        
        // 2. Check embedded signature (Romduol-signed)
        const embedded = await this.extractEmbeddedSignature(vsixPath);
        if (embedded) {
            return this.verifySignature(vsixPath, embedded, metadata);
        }
        
        // 3. No signature
        return { trusted: false, reason: 'No signature found', warning: true };
    }
    
    private async verifySignature(vsixPath: string, sig: VSIXSignature, metadata: IGalleryExtension): Promise<VerificationResult> {
        // Verify certificate chain
        const chainValid = await this.verifyChain(sig.certificate, this.trustedRoots);
        if (!chainValid) {
            return { trusted: false, reason: 'Invalid certificate chain' };
        }
        
        // Verify signature matches VSIX content
        const hash = await this.computeHash(vsixPath, sig.algorithm);
        const valid = await this.verifyRSASignature(hash, sig.signature, sig.certificate);
        
        // Verify metadata matches
        const metadataMatch = this.verifyMetadata(metadata, sig.certificate);
        
        return { 
            trusted: valid && metadataMatch, 
            reason: valid ? 'Verified' : 'Signature mismatch',
            publisher: this.extractPublisher(sig.certificate)
        };
    }
}
```

### 2.3 Trusted Root Certificates

| Root | Purpose | Source |
|------|---------|--------|
| Open VSX Root | Verify Open VSX signed extensions | Bundled, updated via releases |
| Romduol Root | Verify Romduol-curated extensions | Bundled, rotated annually |
| Enterprise Root | Verify private registry extensions | Configured per-organization |

---

## 3. Extension Compatibility

### 3.1 Supported API Surface

| API Category | Support Level | Notes |
|--------------|---------------|-------|
| **Core** | Full | `vscode.*` namespace |
| **Window** | Full | `window.*`, `workspace.*` |
| **Languages** | Full | LSP 3.17+, diagnostics, completion |
| **Debug** | Full | DAP integration |
| **SCM** | Full | Git, custom SCM providers |
| **Tasks** | Full | Task providers, shell execution |
| **Terminal** | Full | `window.createTerminal` |
| **Authentication** | Modified | No GitHub/Microsoft; custom providers |
| **Notebooks** | Full | Notebook API |
| **Webviews** | Full | CSP enforced |
| **Proposed APIs** | Selective | No Romduol-specific proposals |

### 3.2 Removed/Replaced Proposed APIs

| Original (Romduol) | Replacement |
|-------------------|-------------|
| `github.romduol.*` | `romduol.agent.*` |
| `inlineChat.*` | `romduol.inline.*` |
| `chat.*` | `romduol.chat.*` |
| `languageModelTools.*` | `romduol.tools.*` |
| `mcp.*` | `romduol.mcp.*` |

### 3.3 Enabled API Proposals (Romduol)

```json
// product.json
{
  "enabledApiProposals": [
    "romduolAgentHost",
    "romduolChat",
    "romduolInlineChat", 
    "romduolMCP",
    "romduolSkills",
    "romduolLLM",
    "romduolTools",
    "romduolSessions",
    "terminalShellIntegration",
    "notebookRenderer",
    "customEditor",
    "virtualWorkspaces"
  ]
}
```

---

## 4. Private Registry Support

### 4.1 Enterprise Configuration

```json
// ~/.romduol/settings.json or workspace .romduol/settings.json
{
  "romduol.marketplace": {
    "registries": [
      {
        "name": "Company Private Registry",
        "url": "https://registry.company.com/vscode/gallery",
        "itemUrl": "https://registry.company.com/vscode/item",
        "auth": {
          "type": "bearer",
          "token": "${env:REGISTRY_TOKEN}"
        },
        "priority": 1
      },
      {
        "name": "Open VSX (Public)",
        "url": "https://open-vsx.org/vscode/gallery",
        "itemUrl": "https://open-vsx.org/vscode/item",
        "priority": 2
      }
    ],
    "allowPublicRegistry": true,
    "signatureVerification": "strict"
  }
}
```

### 4.2 Registry Aggregation

```typescript
// src/vs/platform/extensionManagement/common/registryAggregator.ts
export class RegistryAggregator {
    private registries: IExtensionRegistry[];
    
    async query(filters: ExtensionQueryFilter[]): Promise<IGalleryExtension[]> {
        // Query all registries in parallel
        const results = await Promise.all(
            this.registries.map(r => r.query(filters).catch(() => []))
        );
        
        // Merge deduplicated by publisher.name@version
        const merged = this.mergeResults(results);
        
        // Sort by registry priority, then relevance
        return this.sortByPriority(merged);
    }
    
    async download(extension: IGalleryExtension): Promise<VSIX> {
        // Try registries in priority order
        for (const registry of this.registries) {
            if (registry.hasExtension(extension)) {
                try {
                    return await registry.download(extension);
                } catch {
                    continue; // Try next registry
                }
            }
        }
        throw new Error('Extension not found in any registry');
    }
}
```

### 4.3 Self-Hosted Open VSX Deployment

```yaml
# docker-compose.yml for enterprise
services:
  open-vsx:
    image: openvsx/registry:latest
    environment:
      - DATABASE_URL=postgresql://user:pass@db:5432/openvsx
      - STORAGE_TYPE=filesystem
      - STORAGE_PATH=/data/storage
      - AUTH_GITHUB_CLIENT_ID=${GITHUB_CLIENT_ID}
      - AUTH_GITHUB_CLIENT_SECRET=${GITHUB_CLIENT_SECRET}
      - CORS_ORIGIN=https://romduol.company.com
    volumes:
      - ./data:/data
    ports:
      - "3000:3000"
  
  db:
    image: postgres:15
    environment:
      - POSTGRES_DB=openvsx
      - POSTGRES_USER=user
      - POSTGRES_PASSWORD=pass
    volumes:
      - ./pgdata:/var/lib/postgresql/data
```

---

## 5. Skill Marketplace

### 5.1 Skill Package Format

Skills are distributed as **VSIX-compatible packages** with additional metadata:

```
skill-package.vsix
├── extension.vsixmanifest    # Standard VSIX manifest
├── SKILL.md                  # Skill manifest (required)
├── scripts/                  # Optional automation scripts
├── templates/                # File templates
├── prompts/                  # Prompt templates
└── assets/                   # Icons, images
```

### 5.2 SKILL.md in Marketplace

```yaml
---
name: "security-audit"
displayName: "Security Audit"
description: "OWASP Top 10 automated security scanning"
version: "1.2.0"
publisher: "romduol"
category: "skills"
tags: ["security", "audit", "owasp", "automation"]
license: "MIT"
repository: "https://github.com/romduol/skill-security-audit"
homepage: "https://romduol.dev/skills/security-audit"
icon: "assets/icon.png"
galleryBanner:
  color: "#8B1A1A"
  theme: "dark"
---
```

### 5.3 Skill Discovery API

```typescript
// Open VSX compatible skill search
interface ISkillSearchResult {
    skills: ISkillMetadata[];
    totalCount: number;
    page: number;
    pageSize: number;
}

interface ISkillMetadata {
    name: string;
    displayName: string;
    description: string;
    version: string;
    publisher: string;
    categories: string[];
    tags: string[];
    rating: number;
    installCount: number;
    updatedAt: string;
    skillManifest: SkillManifest;  // Parsed SKILL.md
}

// Endpoints
// GET /api/skills/search?q=security&category=quality&tags=owasp
// GET /api/skills/{publisher}/{name}/versions
// GET /api/skills/{publisher}/{name}/{version}/vspackage
```

### 5.4 Skill Installation Flow

```
User: "Romduol: Browse Skills"
    │
    ▼
Skill View → Search Open VSX (category: skills) → Display Results
    │
    ▼
User Clicks "Install"
    │
    ▼
Download VSIX → Verify Signature → Extract to ~/.romduol/skills/
    │
    ▼
Parse SKILL.md → Validate → Register in Skill Registry
    │
    ▼
Skill appears in "Romduol: Skills" view + available to Agent
```

---

## 6. Built-in Extensions (Curated)

### 6.1 Shipped Extensions

| Extension ID | Description | Category |
|--------------|-------------|----------|
| `romduol.theme-romduol-dark` | Official dark theme (Gold/Red) | Theme |
| `romduol.theme-romduol-light` | Official light theme (Gold/Red) | Theme |
| `romduol.theme-khmer` | Khmer-inspired syntax highlighting | Theme |
| `romduol.romduol-chat` | AI Chat (provider-agnostic) | AI |
| `romduol.romduol-agent` | Agent Mode core | AI |
| `romduol.romduol-skills` | Skills system UI | AI |
| `romduol.romduol-mcp` | MCP server management | AI |
| `romduol.khmer-localization` | Khmer (km-KH) language pack | Localization |
| `romduol.romduol-migration` | Romduol settings/keymap migration | Migration |

### 6.2 Built-in Extension Bundle

```typescript
// build/lib/builtInExtensions.ts
export const builtInExtensions = [
    // Themes (load first)
    { id: 'romduol.theme-romduol-dark', path: 'extensions/theme-romduol-dark' },
    { id: 'romduol.theme-romduol-light', path: 'extensions/theme-romduol-light' },
    { id: 'romduol.theme-khmer', path: 'extensions/theme-khmer' },
    
    // Core Romduol (load early)
    { id: 'romduol.romduol-chat', path: 'extensions/romduol-chat' },
    { id: 'romduol.romduol-agent', path: 'extensions/romduol-agent' },
    { id: 'romduol.romduol-skills', path: 'extensions/romduol-skills' },
    { id: 'romduol.romduol-mcp', path: 'extensions/romduol-mcp' },
    
    // Localization
    { id: 'romduol.khmer-localization', path: 'extensions/khmer-localization' },
    
    // Migration helper
    { id: 'romduol.romduol-migration', path: 'extensions/romduol-migration' },
];
```

---

## 7. Recommendations Engine

### 7.1 Local-First ML Recommendations

```typescript
// src/vs/platform/extensionManagement/common/localRecommendations.ts
export class LocalRecommendationEngine {
    private model: RecommendationModel;  // TensorFlow.js / ONNX Runtime
    
    async getRecommendations(context: RecommendationContext): Promise<ExtensionRecommendation[]> {
        // Features: installed extensions, workspace languages, recent activity
        const features = this.extractFeatures(context);
        
        // Run local model (no network)
        const scores = await this.model.predict(features);
        
        // Filter by compatibility + user preferences
        return this.filterAndRank(scores, context);
    }
    
    private extractFeatures(context: RecommendationContext): FeatureVector {
        return {
            languages: context.workspaceLanguages,
            installedExtensions: context.installedExtensionIds,
            recentCommands: context.recentCommands,
            hasGit: context.hasGitRepo,
            projectType: context.projectType,  // node, python, rust, etc.
        };
    }
}
```

### 7.2 Recommendation Categories

| Category | Trigger | Example |
|----------|---------|---------|
| **Language Support** | New file type opened | "Install Python extension for .py files" |
| **Framework** | package.json / Cargo.toml detected | "Add React snippets for this project" |
| **Quality** | Git hooks / CI config | "Prettier for consistent formatting" |
| **AI/skills** | Agent Mode used | "Try code-review skill for PRs" |
| **Productivity** | Repeated manual tasks | "Terminal runner for npm scripts" |

---

## 8. Extension Management UI

### 8.1 Extensions View (IDE Mode)

```
┌─────────────────────────────────────────────────────────────┐
│ Extensions (Romduol)                    [Search] [Filter]  │
├─────────────────────────────────────────────────────────────┤
│ INSTALLED                                                    │
│ ┌─────────────────────────────────────────────────────────┐ │
│ │ 🌸 Romduol Dark Theme          @romduol    v1.0.0      │ │
│ │    Official dark theme with Romduol Gold accents       │ │
│ │    [Disable] [Uninstall] [⚙]                           │ │
│ └─────────────────────────────────────────────────────────┘ │
│ RECOMMENDED                                                  │
│ ┌─────────────────────────────────────────────────────────┐ │
│ │ 🤖 Python                    @ms-python  v2024.1.0     │ │
│ │    IntelliSense, debugging, testing for Python         │ │
│ │    [Install] ⭐ 4.8 (125k)                             │ │
│ └─────────────────────────────────────────────────────────┘ │
│ POPULAR SKILLS                                               │
│ ┌─────────────────────────────────────────────────────────┐ │
│ │ 🔒 Security Audit              @romduol    v1.2.0      │ │
│ │    OWASP Top 10 automated scanning                     │ │
│ │    [Install Skill] ⭐ 4.9 (2.3k)                       │ │
│ └─────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────┘
```

### 8.2 Skills View (Agent Mode)

```
┌─────────────────────────────────────────────────────────────┐
│ Skills                              [Browse] [Installed]   │
├─────────────────────────────────────────────────────────────┤
│ INSTALLED SKILLS                                             │
│ ┌─────────────────────────────────────────────────────────┐ │
│ │ 🔒 security-audit               v1.2.0  [Enabled]  ⚙  │ │
│ │    OWASP Top 10 automated security scanning            │ │
│ │    Arguments: pr_number, focus                         │ │
│ └─────────────────────────────────────────────────────────┘ │
│ MARKETPLACE SKILLS                                           │
│ ┌─────────────────────────────────────────────────────────┐ │
│ │ 🧪 generate-tests               v1.0.0  [Install]      │ │
│ │    Unit/integration test generation                     │ │
│ │    Arguments: framework, coverage_target               │ │
│ └─────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────┘
```

---

## 9. Migration from VS Code Marketplace

### 9.1 User Migration Path

| Scenario | Path |
|----------|------|
| **Fresh install** | Open VSX only |
| **VS Code user** | Settings sync → re-install from Open VSX |
| **Enterprise** | Configure private registry + allow public fallback |
| **Romduol user** | Romduol Migration Extension auto-installs equivalents |

### 9.2 Romduol Migration Extension

```typescript
// extensions/romduol-migration/src/extension.ts
export async function activate(context: vscode.ExtensionContext) {
    // 1. Detect Romduol settings
    const copilotConfig = getConfiguration('github.romduol');
    const chatConfig = getConfiguration('chat');
    
    // 2. Map to Romduol equivalents
    const mappings = {
        'github.romduol.enable': 'romduol.agent.enabled',
        'github.romduol.editor.enable': 'romduol.inline.enabled',
        'chat.agent.enabled': 'romduol.agent.mode',
        'github.romduol.advanced': 'romduol.agent.advancedSettings',
    };
    
    // 3. Apply mappings with user confirmation
    for (const [oldKey, newKey] of Object.entries(mappings)) {
        if (copilotConfig.has(oldKey)) {
            await migrateSetting(oldKey, newKey, copilotConfig.get(oldKey));
        }
    }
    
    // 4. Suggest equivalent extensions
    const equivalents = [
        { romduol: 'GitHub.romduol', romduol: 'romduol.romduol-chat' },
        { romduol: 'GitHub.romduol-chat', romduol: 'romduol.romduol-agent' },
    ];
    
    await showMigrationGuide(equivalents);
}
```

---

## 10. Publishing to Open VSX

### 10.1 Publisher Setup

```bash
# 1. Create publisher account on open-vsx.org
# 2. Generate Personal Access Token
# 3. Configure in CI/CD

# .github/workflows/publish.yml
- name: Publish to Open VSX
  uses: HaaLeo/publish-vscode-extension@v2
  with:
    pat: ${{ secrets.OPEN_VSX_TOKEN }}
    registryUrl: https://open-vsx.org
```

### 10.2 Romduol Namespace

| Publisher | Purpose |
|-----------|---------|
| `romduol` | Official Romduol extensions & skills |
| `romduol-community` | Community-curated (reviewed) |
| `romduol-enterprise` | Enterprise-only (private registry) |

---

## 11. Marketplace Analytics (Privacy-First)

### 11.1 Opt-In Telemetry

```json
{
  "romduol.marketplace.telemetry": {
    "enabled": false,
    "events": {
      "extensionInstall": true,
      "extensionUninstall": true,
      "searchQuery": false,
      "recommendationClick": false
    },
    "anonymize": true,
    "retentionDays": 30
  }
}
```

### 11.2 Local Analytics Dashboard

```
┌─────────────────────────────────────────────────────────────┐
│ Marketplace Insights (Local Only)                           │
├─────────────────────────────────────────────────────────────┤
│ Extensions Installed: 47                                    │
│ Skills Installed: 12                                        │
│ Most Used: Python, GitLens, Romduol Dark Theme             │
│ Search Queries (30d): 23                                    │
│ Recommendations Accepted: 5/8                               │
│                                                             │
│ [ ] Share anonymous usage with Romduol team                │
└─────────────────────────────────────────────────────────────┘
```

---

## 12. Offline / Air-Gapped Support

### 12.1 Offline Extension Installation

```bash
# Manual VSIX install
romduol --install-extension /path/to/extension.vsix

# Bulk install from directory
romduol --install-extensions /offline/extensions/

# Generate offline bundle for air-gapped deployment
romduol --create-offline-bundle --output /deploy/bundle.tar.gz
```

### 12.2 Offline Bundle Format

```
bundle.tar.gz
├── manifest.json           # List of extensions + versions
├── extensions/
│   ├── publisher.name-1.0.0.vsix
│   └── ...
├── skills/
│   ├── publisher.skill-1.0.0.vsix
│   └── ...
└── signatures/
    ├── publisher.name-1.0.0.vsix.sig
    └── ...
```

---

## 13. Release & Update Channels

| Channel | Source | Update Frequency |
|---------|--------|------------------|
| **Stable** | Open VSX (tagged releases) | Monthly |
| **Insiders** | Open VSX (pre-releases) | Daily |
| **Enterprise** | Private registry | On-demand |

---

## 14. Acceptance Criteria

### Phase 1 (Core Marketplace)
- [ ] Open VSX search returns results
- [ ] Extension install/uninstall works
- [ ] VSIX signature verification (Open VSX + Romduol roots)
- [ ] Private registry configuration functional
- [ ] Built-in extensions load correctly

### Phase 2 (Skills Marketplace)
- [ ] Skill search (category filter) works
- [ ] Skill install → appears in Skills view
- [ ] Skill execution from marketplace skill
- [ ] SKILL.md validation on install

### Phase 3 (Enterprise)
- [ ] Multiple registry aggregation
- [ ] Priority-based fallback
- [ ] Air-gapped bundle install
- [ ] Enterprise root certificate config

### Phase 4 (Polish)
- [ ] Local recommendations engine
- [ ] Migration extension functional
- [ ] Offline mode fully working
- [ ] Performance: search < 500ms, install < 10s

---

*Document Version: 1.0*  
*Status: Phase 0 Complete — Awaiting Review*