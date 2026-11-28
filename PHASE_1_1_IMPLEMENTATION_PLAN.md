# Phase 1.1 Fork & Rebrand - Detailed Implementation Plan

**Version:** 1.0  
**Target Repository:** `romduol/romduol` (fork of `microsoft/vscode`)  
**Reference Documents:** ADR-001, ADR-012, ARCHITECTURE.md §10.2, PRODUCT.md, MARKETPLACE.md, ROADMAP.md, SECURITY.md  

---

## Overview

This plan transforms the VS Code (Code-OSS) fork into **Romduol IDE** through systematic rebranding, Copilot removal, marketplace configuration, and build pipeline setup. The Rust sidecar (`romduol-core`) exists separately and will be embedded during packaging.

---

## 1. Repository Setup (ADR-001)

### 1.1 Fork Creation
- [ ] Fork `microsoft/vscode` → `romduol/romduol` on GitHub
- [ ] Clone fork locally with full history
- [ ] Configure upstream remote: `git remote add upstream https://github.com/microsoft/vscode.git`
- [ ] Create `romduol-main` branch from upstream `main` for ongoing rebase
- [ ] Enable GitHub Actions with required secrets (code signing certs, Open VSX token)

### 1.2 Branch Strategy
```
romduol-main       ← tracks upstream/main (rebase only)
romduol-dev        ← development branch (PRs target here)
romduol-release/*  ← release branches
```

---

## 2. product.json Overrides (ARCHITECTURE.md §10.2)

**File:** `product.json` (root of repo)

### 2.1 Core Identity Fields
```json
{
  "nameShort": "Romduol",
  "nameLong": "Romduol IDE",
  "applicationName": "romduol",
  "dataFolderName": ".romduol",
  "urlProtocol": "romduol",
  "win32MutexName": "romduolide",
  "win32DirName": "Romduol IDE",
  "win32NameVersion": "Romduol IDE",
  "win32AppUserModelId": "Romduol.RomduolIDE",
  "win32ShellNameShort": "Romduol",
  "win32UserAppId": "Romduol.RomduolIDE",
  "darwinBundleIdentifier": "com.romduol.ide",
  "linuxShortName": "romduol",
  "linuxName": "Romduol IDE",
  "linuxIconName": "romduol",
  "quality": "stable",
  "commit": "<auto-filled-by-build>",
  "version": "1.0.0",
  "date": "<auto-filled-by-build>",
  "publisher": "Romduol Team",
  "publisherDisplayName": "Romduol Team",
  "licenseName": "MIT",
  "licenseUrl": "https://github.com/romduol/romduol/blob/main/LICENSE"
}
```

### 2.2 Gallery / Marketplace Configuration (MARKETPLACE.md)
```json
{
  "extensionsGallery": {
    "serviceUrl": "https://open-vsx.org/vscode/gallery",
    "itemUrl": "https://open-vsx.org/vscode/item",
    "cacheUrl": "https://open-vsx.org/vscode/gallery",
    "controlUrl": "",
    "recommendationsUrl": "https://open-vsx.org/vscode/gallery/-/recommendations",
    "privateRegistry": {
      "enabled": true,
      "registries": [
        {
          "id": "enterprise",
          "name": "Enterprise Registry",
          "serviceUrl": "https://registry.enterprise.example/vscode/gallery",
          "itemUrl": "https://registry.enterprise.example/vscode/item",
          "managementUrl": "https://registry.enterprise.example/manage"
        }
      ]
    }
  },
  "extensionEnabledApiProposals": [],
  "extensionAllowedApiProposals": []
}
```

### 2.3 Branding Colors (ADR-012)
```json
{
  "branding": {
    "icon": "resources/romduol/icon.png",
    "color": "#D4A843",
    "secondaryColor": "#8B1A1A"
  }
}
```

### 2.4 Copilot Removal (ADR-009) - Ensure These Are ABSENT
```json
// REMOVE THESE FIELDS COMPLETELY:
"defaultChatAgent": "",
"copilotAiApiEndpoint": "",
"copilotChatApiEndpoint": "",
"copilotProxyApiEndpoint": "",
"githubAuthentication": {},
"copilotChatEnabled": false,
"enableProposedApi": false
```

### 2.5 Update / Crash Reporter / Telemetry
```json
{
  "updateUrl": "https://updates.romduol.dev",
  "enableTelemetry": false,
  "crashReporter": {
    "enabled": false,
    "endpoint": ""
  },
  "telemetryLevel": "off",
  "enableSmokeTestDriver": false,
  "enableProposedApi": false
}
```

### 2.6 Khmer Localization (ADR-012, PRODUCT.md)
```json
{
  "localizedLanguages": ["en", "km"],
  "defaultLocale": "km",
  "supportedLocales": ["en", "km"],
  "translations": {
    "km": "https://translations.romduol.dev/km"
  }
}
```

### 2.7 Extension Recommendations (Romduol-built)
```json
{
  "extensionsRecommendations": [
    "romduol.khmer-support",
    "romduol.buddhist-calendar",
    "romduol.agent-skills"
  ],
  "unwantedRecommendations": [
    "github.copilot",
    "github.copilot-chat",
    "ms-vscode.vscode-github-copilot"
  ]
}
```

---

## 3. File Renames & Identifier Replacements (ADR-001, ADR-012)

### 3.1 Package.json Metadata (Root)
**File:** `package.json`
```json
{
  "name": "romduol",
  "version": "1.0.0",
  "description": "Romduol IDE - A Khmer-native AI-powered code editor",
  "author": "Romduol Team <team@romduol.dev>",
  "license": "MIT",
  "repository": {
    "type": "git",
    "url": "https://github.com/romduol/romduol.git"
  },
  "homepage": "https://romduol.dev",
  "bugs": {
    "url": "https://github.com/romduol/romduol/issues"
  },
  "product": "product.json"
}
```

### 3.2 Global String Replacements (Automated + Manual Review)

| Search Pattern | Replace With | Files/Paths |
|----------------|--------------|-------------|
| `Visual Studio Code` | `Romduol IDE` | All `.md`, `.ts`, `.json`, `.html` |
| `VS Code` | `Romduol` | All |
| `Code - OSS` | `Romduol` | All |
| `code-oss` | `romduol` | All (case-sensitive) |
| `vscode` | `romduol` | Paths, URLs, identifiers |
| `Microsoft Corporation` | `Romduol Team` | License headers, package.json |
| `Microsoft` | `Romduol` | Comments, strings (not in third-party libs) |
| `https://code.visualstudio.com` | `https://romduol.dev` | All |
| `https://marketplace.visualstudio.com` | `https://open-vsx.org` | All |
| `vscode:` (protocol) | `romduol:` | All |
| `.vscode` (folder) | `.romduol` | Config paths |
| `Code` (app name) | `Romduol` | Window titles, menus |
| `Insiders` | `Romduol Insiders` | Quality builds |

### 3.3 Critical Files Requiring Manual Review
| File | Changes Needed |
|------|----------------|
| `resources/darwin/Info.plist` | Bundle ID, display name, icon |
| `resources/linux/debian/control` | Package name, description |
| `resources/linux/rpm/romduol.spec` | Package spec |
| `resources/win32/code.iss` | Inno Setup script - app name, GUID, paths |
| `resources/win32/resources.pri` | Resource definitions |
| `src/vs/platform/product/node/productService.ts` | Product configuration |
| `src/vs/workbench/browser/workbench.html` | Title, meta tags |
| `src/vs/workbench/services/configuration/common/configurationService.ts` | Settings namespace |
| `src/vs/base/common/labels.ts` | Path label formatting |
| `src/vs/platform/environment/node/argv.ts` | CLI argument parsing |

### 3.4 Namespace Replacements (TypeScript)
| Old Namespace | New Namespace |
|---------------|---------------|
| `vscode` | `romduol` (in extension APIs) |
| `VSCode` | `Romduol` (in class names) |
| `Code` | `Romduol` (in class names) |
| `ms.vscode` | `romduol` (extension IDs) |

**Note:** Do NOT rename internal VS Code module paths (e.g., `vs/...`) - only user-facing identifiers.

---

## 4. Asset Requirements (ADR-012)

### 4.1 App Icons
**Directory:** `resources/romduol/`

| Platform | Sizes | Format | File Names |
|----------|-------|--------|------------|
| Windows | 16, 32, 48, 256 | `.ico` | `romduol.ico` (multi-res) |
| macOS | 16, 32, 64, 128, 256, 512, 1024 | `.icns` | `romduol.icns` |
| Linux | 16, 24, 32, 48, 64, 128, 256, 512 | `.png` | `romduol-{size}.png` |
| Web/Store | 128, 256, 512 | `.png` | `icon-{size}.png` |

**Design Spec (ADR-012):**
- Romduol flower (5 petals) in Gold `#D4A843` on Khmer Red `#8B1A1A` background
- Khmer ornamental border optional
- High contrast for accessibility

### 4.2 Splash Screen
**File:** `resources/romduol/splash.png` (1600×1000) + `splash@2x.png` (3200×2000)

**Design:** Angkor Wat silhouette + Romduol flower, gradient Gold→Red background, "Romduol IDE" in Khmer + Latin script

### 4.3 Activity Bar Icons (SVG)
**Directory:** `resources/romduol/activitybar/`

| Icon | File | States |
|------|------|--------|
| Explorer | `explorer.svg` | default, active, hover |
| Search | `search.svg` | default, active, hover |
| Source Control | `scm.svg` | default, active, hover |
| Run/Debug | `debug.svg` | default, active, hover |
| Extensions | `extensions.svg` | default, active, hover |
| **Romduol (NEW)** | `romduol.svg` | default, active, hover |
| Terminal | `terminal.svg` | default, active, hover |
| Account | `account.svg` | default, active, hover |

**Style:** Monoline, 16×16px viewBox, Gold `#D4A843` fill (active), `#9CA3AF` (inactive)

### 4.4 File Icons (VS Code File Icon Theme)
**Directory:** `resources/romduol/file-icons/`

- `romduol-folder.svg`, `romduol-file.svg`
- Language-specific: `.km` (Khmer), `.skill` (skills), `.mcp` (MCP configs)
- Generate via `gulp compile:file-icons`

### 4.5 Color Theme (ADR-012)
**Files:** 
- `src/vs/workbench/contrib/themes/romduol-dark-color-theme.json`
- `src/vs/workbench/contrib/themes/romduol-light-color-theme.json`

**Dark Palette:**
```json
{
  "colors": {
    "activityBar.background": "#1E1E1E",
    "activityBar.foreground": "#D4A843",
    "sideBar.background": "#252526",
    "statusBar.background": "#007ACC",
    "titleBar.activeBackground": "#1E1E1E",
    "editor.background": "#1E1E1E",
    "editor.foreground": "#D4D4D4",
    "romduol.gold": "#D4A843",
    "romduol.red": "#8B1A1A"
  }
}
```

**Light Palette:**
```json
{
  "colors": {
    "activityBar.background": "#FDFBF7",
    "activityBar.foreground": "#8B1A1A",
    "sideBar.background": "#F3F3F3",
    "editor.background": "#FFFFFF",
    "romduol.gold": "#B8902E",
    "romduol.red": "#8B1A1A"
  }
}
```

---

## 5. License Headers (ADR-001, ADR-012)

### 5.1 Header Template
```typescript
// Copyright (c) 2024-present Romduol Team. All rights reserved.
// Licensed under the MIT License. See LICENSE in the project root for license information.
```

### 5.2 Files to Update
- All `.ts`, `.js`, `.json`, `.html`, `.css`, `.scss` files in `src/`
- All files in `resources/`
- `package.json`, `product.json`, `vscode.d.ts`
- **Exclude:** `node_modules/`, `.git/`, third-party libraries in `extensions/`

### 5.3 Automation Script
```bash
# Run from repo root
npx license-header --template LICENSE_HEADER_TEMPLATE --pattern "**/*.{ts,js,json,html,css,scss}" --exclude "node_modules/**" --exclude "extensions/**"
```

---

## 6. Copilot Removal Checklist (ADR-009)

### 6.1 Directories to DELETE
| Path | Action |
|------|--------|
| `extensions/copilot/` | **DELETE ENTIRELY** (160+ enabledApiProposals) |
| `extensions/copilot-chat/` | **DELETE ENTIRELY** |
| `extensions/github-copilot/` | **DELETE ENTIRELY** |

### 6.2 Files to MODIFY (Remove Copilot References)

| File | Changes |
|------|---------|
| `product.json` | Remove all `copilot*`, `defaultChatAgent`, `githubAuthentication` fields |
| `src/vs/workbench/contrib/chat/` | **REPLACE** with Romduol chat implementation |
| `src/vs/workbench/contrib/inlineChat/` | **REPLACE** with Romduol inline chat |
| `src/vs/workbench/services/agentHost/` | **REPLACE** with Romduol Agent Host |
| `src/vs/workbench/contrib/mcp/` | Remove Copilot-specific config, keep MCP core |
| `src/vs/platform/extensionManagement/common/extensionGalleryService.ts` | Remove `X-Market-Client-Id: VSCode` header |
| `src/vs/workbench/services/authentication/browser/githubAuthenticationProvider.ts` | **DELETE** |
| `src/vs/workbench/contrib/welcome/` | Replace with Romduol onboarding |
| `src/vs/workbench/contrib/walkthrough/` | Replace with Romduol walkthrough |

### 6.3 CI Check for Residual Copilot References
Add to `.github/workflows/check-copilot-removal.yml`:
```yaml
- name: Check for Copilot references
  run: |
    if grep -r -i "copilot" --include="*.ts" --include="*.json" --include="*.md" src/ extensions/ product.json; then
      echo "ERROR: Copilot references found"
      exit 1
    fi
```

---

## 7. Open VSX Marketplace Integration (MARKETPLACE.md)

### 7.1 ExtensionGalleryService Modifications
**File:** `src/vs/platform/extensionManagement/common/extensionGalleryService.ts`

```typescript
// Replace Microsoft Marketplace headers
const OPEN_VSX_HEADERS = {
  'X-Market-Client-Id': 'romduol',
  'X-Market-Client-Version': packageJson.version,
  'Accept': 'application/vscode.vsix;version=1.0'
};

// Implement VSIX signature verification
async function verifyVSIXSignature(vsix: Buffer, publicKey: string): Promise<boolean> {
  // Ed25519 verification using Open VSX public key
}
```

### 7.2 Private Registry Support
**File:** `src/vs/platform/extensionManagement/common/extensionManagementService.ts`

```typescript
interface PrivateRegistry {
  id: string;
  name: string;
  serviceUrl: string;
  itemUrl: string;
  managementUrl: string;
  token?: string; // From secure storage
}
```

### 7.3 Extension Install/Update Flow
- [ ] Implement VSIX download with progress
- [ ] Signature verification before install
- [ ] Rollback on verification failure
- [ ] Private registry authentication (token-based)

---

## 8. Build Pipeline Modifications (ADR-010)

### 8.1 Gulp Tasks
**File:** `gulpfile.ts` / `build/gulpfile.ts`

```typescript
// Add Romduol-specific tasks
gulp.task('compile:romduol-core', async () => {
  // Build Rust workspace: cargo build --release --workspace
  // Copy binaries to .build/romduol-core/{platform}/
});

gulp.task('package:romduol', gulp.series(
  'clean',
  'compile:romduol-core',
  'compile',
  'bundle:romduol',
  'package:romduol:win32',
  'package:romduol:darwin',
  'package:romduol:linux'
));

gulp.task('bundle:romduol', async () => {
  // Inject romduol-core binary into Electron app
  // Sign binaries (Windows: signtool, macOS: codesign, Linux: gpg)
});
```

### 8.2 Rust Workspace Integration
- **Pre-build:** `cargo build --release --workspace --target <triple>`
- **Copy:** `romduol-sidecar` binary → `.build/romduol-core/{platform}/romduol-sidecar`
- **Bundle:** Electron `extraResources` includes `romduol-core/`

### 8.3 Platform-Specific Packaging

| Platform | Output | Tool |
|----------|--------|------|
| Windows | `Romduol-Setup-1.0.0.exe` | Inno Setup + signtool |
| macOS | `Romduol-1.0.0-universal.dmg` | `create-dmg` + `codesign` + `notarize` |
| Linux | `romduol_1.0.0_amd64.deb`, `.rpm`, `.AppImage` | `electron-builder` |

---

## 9. Khmer Localization (ADR-012, PRODUCT.md)

### 9.1 Language Pack Structure
**Directory:** `src/vs/nls/`

```
src/vs/nls/
├── messages.km.json          # Main translations
├── messages.km.buddhist.json # Buddhist calendar terms
├── messages.km.font.json     # Khmer UI font config
└── bundle/
    └── km/                   # Compiled bundles
```

### 9.2 Required Translations
| Category | Keys (Est.) |
|----------|-------------|
| Core UI (menus, dialogs, commands) | ~2,000 |
| Settings descriptions | ~500 |
| Welcome/Onboarding | ~100 |
| Buddhist calendar terms | ~50 |
| Khmer proverbs (empty states) | ~30 |

### 9.3 Font Configuration
**File:** `src/vs/platform/configuration/common/configurationRegistry.ts`

```json
{
  "romduol.font.family": {
    "type": "string",
    "default": "'Khmer OS Battambang', 'Noto Sans Khmer', sans-serif",
    "description": "Khmer UI font family"
  },
  "romduol.calendar.system": {
    "type": "string",
    "enum": ["gregorian", "buddhist"],
    "default": "buddhist",
    "description": "Calendar system for date display"
  }
}
```

### 9.4 Date/Time Localization
- Use `Intl.DateTimeFormat('km-KH-u-ca-buddhist', ...)` for Buddhist calendar
- Gregorian dates shown in parentheses: `២០២៤-១២-២༥ (2024-12-25)`

---

## 10. Settings Namespace Migration

### 10.1 Namespace Changes
| Old | New |
|-----|-----|
| `workbench.*` | `romduol.workbench.*` |
| `editor.*` | `romduol.editor.*` |
| `extensions.*` | `romduol.extensions.*` |
| `terminal.*` | `romduol.terminal.*` |

### 10.2 Migration Script
**File:** `src/vs/workbench/services/configuration/common/configurationMigration.ts`

```typescript
function migrateSettings(oldSettings: any): any {
  const migrated = { ...oldSettings };
  // Map old keys to new romduol.* namespace
  // Preserve user values, add deprecation warnings
  return migrated;
}
```

---

## 11. Command Palette Prefix

### 11.1 Prefix: `Romduol:`
**File:** `src/vs/workbench/contrib/commands/common/commandsRegistry.ts`

```typescript
// All Romduol-specific commands use "Romduol:" prefix
// Example: "Romduol: Switch Mode", "Romduol: Browse Skills"
```

### 11.2 Commands to Rename
| Old Command | New Command |
|-------------|-------------|
| `View: Toggle Activity Bar` | `Romduol: Toggle Activity Bar` |
| `Help: About` | `Romduol: About` |
| `Workbench: Toggle Mode` | `Romduol: Switch Mode` |

---

## 12. CI/CD Pipeline (GitHub Actions)

### 12.1 Workflow Files
**Directory:** `.github/workflows/`

| File | Purpose |
|------|---------|
| `ci.yml` | Build + test on PR |
| `build-romduol.yml` | Nightly/release builds |
| `check-copilot-removal.yml` | Verify no Copilot refs |
| `check-branding.yml` | Verify branding consistency |
| `release.yml` | Tag → build → sign → publish |

### 12.2 Build Matrix
```yaml
strategy:
  matrix:
    platform: [windows-x64, windows-arm64, darwin-x64, darwin-arm64, linux-x64, linux-arm64]
    include:
      - platform: windows-x64
        target: x86_64-pc-windows-msvc
      - platform: linux-x64
        target: x86_64-unknown-linux-gnu
      # ... etc
```

### 12.3 Rust Build in CI
```yaml
- name: Build romduol-core
  run: |
    cd romduol-core
    cargo build --release --workspace --target ${{ matrix.target }}
    cp target/${{ matrix.target }}/release/romduol-sidecar* ../.build/romduol-core/${{ matrix.platform }}/
```

---

## 13. Verification Checklist (Pre-Release)

### 13.1 Branding Verification
- [ ] App icon appears in title bar, dock, taskbar, installer
- [ ] Splash screen shows on startup
- [ ] Activity bar icons use Romduol style
- [ ] Color theme (Gold/Red) applied in Dark/Light
- [ ] "Romduol IDE" in window title, About dialog
- [ ] `.romduol` data folder created on first run
- [ ] `romduol://` protocol registered

### 13.2 Copilot Removal Verification
- [ ] Zero `copilot` strings in `src/`, `extensions/`, `product.json`
- [ ] No GitHub Copilot auth provider
- [ ] No Copilot telemetry events
- [ ] Chat/Inline Chat replaced with Romduol implementation
- [ ] Marketplace header is `X-Market-Client-Id: romduol`

### 13.3 Marketplace Verification
- [ ] Extensions install from Open VSX
- [ ] Extension search works
- [ ] Private registry configurable
- [ ] VSIX signature verification enforced
- [ ] Recommendations show Romduol extensions

### 13.4 Khmer Localization Verification
- [ ] UI renders in Khmer (km-KH)
- [ ] Khmer font loads correctly
- [ ] Buddhist calendar shows in date pickers
- [ ] Empty states show Khmer proverbs
- [ ] RTL/LTR handling correct

### 13.5 Build Verification
- [ ] `gulp package:romduol` produces installers for all platforms
- [ ] Installers code-signed (Windows/macOS)
- [ ] Rust sidecar embedded and executable
- [ ] Auto-updater configured with Romduol update URL

---

## 14. Task Breakdown & Effort Estimates

| # | Task | Effort | Dependencies |
|---|------|--------|--------------|
| 1 | Fork repo + configure remotes | 0.5 day | - |
| 2 | Apply product.json overrides | 1 day | 1 |
| 3 | Global string replacements (automated) | 1 day | 1 |
| 4 | Manual file review (critical paths) | 2 days | 3 |
| 5 | Create/generate all brand assets | 3 days | - |
| 6 | Replace license headers | 0.5 day | 1 |
| 7 | Delete Copilot extensions | 0.5 day | 1 |
| 8 | Remove Copilot from product.json | 0.5 day | 1 |
| 9 | Replace chat/inlineChat/agentHost | 5 days | 7,8 |
| 10 | Modify ExtensionGalleryService | 2 days | 2 |
| 11 | Implement private registry support | 1 day | 10 |
| 12 | Add Khmer localization files | 3 days | - |
| 13 | Configure gulp build for Romduol | 2 days | 1 |
| 14 | Integrate romduol-core build | 2 days | 13 |
| 15 | Platform packaging (Win/Mac/Linux) | 3 days | 13,14 |
| 16 | CI/CD pipeline setup | 2 days | 1 |
| 17 | Copilot removal CI check | 0.5 day | 16 |
| 18 | Branding verification CI check | 0.5 day | 16 |
| 19 | End-to-end testing | 2 days | 15 |
| 20 | Documentation updates | 1 day | All |

**Total: ~33 days (6.5 weeks)** — aligns with Phase 1 target (Weeks 3-5)

---

## 15. Risk Mitigation

| Risk | Mitigation |
|------|------------|
| Upstream rebase breaks rebranding | Automated rebase test in CI; maintain `romduol-main` branch |
| Missing Copilot references | Automated grep check in CI + manual audit |
| Asset pipeline fails | Generate icons via script from master SVG; verify in CI |
| Khmer font not rendering | Bundle font with app; test on clean VMs |
| Rust sidecar not bundled | Verify `.build/romduol-core/` in Electron `extraResources` |
| Open VSX rate limits | Implement local cache; private registry fallback |

---

## 16. Deliverables

1. **Forked Repository:** `github.com/romduol/romduol` with all changes
2. **Working Build:** `gulp package:romduol` → signed installers (Win/Mac/Linux)
3. **No Copilot:** Zero references in codebase
4. **Open VSX:** Extensions install/update from Open VSX
5. **Khmer UI:** Full localization with Buddhist calendar
6. **Brand Assets:** Complete icon set, splash, themes
7. **CI Pipeline:** Green builds on all platforms
8. **Rust Sidecar:** Embedded, starts on launch, responds to health check

---

## 17. Next Phase Preparation

Upon completion of Phase 1.1:
- Phase 1.2: Implement Romduol Chat (replaces Copilot Chat)
- Phase 1.3: Implement Romduol Agent Host (replaces agentHost)
- Phase 1.4: Complete Rust workspace integration
- Phase 1.5: IPC layer (Main ↔ Rust) functional

---

*Document Version: 1.0*  
*Generated from: ADR-001, ADR-012, ARCHITECTURE.md §10.2, PRODUCT.md, MARKETPLACE.md, ROADMAP.md, SECURITY.md*