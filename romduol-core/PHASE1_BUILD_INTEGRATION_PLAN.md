# Phase 1 Build Integration - Implementation Plan

## Overview
This plan covers the build system integration for the Romduol IDE Rust sidecar project. The project is a Rust workspace with 9 crates producing a single binary (`romduol-sidecar`) that communicates with VS Code via JSON-RPC over stdio.

---

## Task List

### 1. Project Infrastructure & Documentation

#### 1.1 Create ARCHITECTURE.md
- [ ] Document overall system architecture per §10 requirements
- [ ] Define crate boundaries and responsibilities
- [ ] Document IPC protocol (JSON-RPC 2.0 over stdio)
- [ ] Document data flow: VS Code ↔ Sidecar ↔ LLM/MCP/Tools
- [ ] Define extension integration points

#### 1.2 Create ADR-010: Build System Selection
- [ ] Record decision: Use xtask + cargo-make for Rust tasks, GitHub Actions for CI
- [ ] Document rationale: Native Rust tooling, cross-platform, no Node.js dependency
- [ ] Define task naming conventions: `compile:romduol-core`, `configure:product`, `bundle:romduol-core`, `package:romduol`

#### 1.3 Create ROADMAP.md with §1.4-1.5
- [ ] §1.4: Build & Release Pipeline (this phase)
- [ ] §1.5: Distribution & Code Signing (this phase)
- [ ] Define milestones and acceptance criteria

---

### 2. Build System Setup (xtask / cargo-make)

#### 2.1 Initialize xtask Workspace
- [ ] Create `xtask/Cargo.toml` with dependencies:
  - `cargo-make` as build task runner
  - `clap` for CLI argument parsing
  - `serde`, `serde_json` for config
  - `anyhow`, `thiserror` for error handling
  - `tempfile`, `walkdir`, `glob` for file operations
  - `sha2` for checksums
  - `reqwest` for downloads (code signing tools)
- [ ] Create `xtask/src/main.rs` with CLI structure
- [ ] Create `xtask/src/tasks/` module structure

#### 2.2 Define cargo-make.toml (Root Task Definitions)
- [ ] Create `cargo-make.toml` in project root
- [ ] Define task: `compile:romduol-core`
  - Runs `cargo build --release --bin romduol-sidecar --workspace`
  - Output: `target/release/romduol-sidecar` (or `.exe` on Windows)
- [ ] Define task: `configure:product`
  - Generates `product.json` with version, build metadata, commit hash
  - Reads version from `Cargo.toml` workspace.package.version
  - Injects git commit hash, build timestamp, rustc version
- [ ] Define task: `bundle:romduol-core`
  - Creates platform-specific bundle structure:
    - `romduol-sidecar-{version}-{platform}/`
    - Binary + required assets (migrations, configs)
  - Platforms: `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`
- [ ] Define task: `package:romduol`
  - Creates distributable archives:
    - Windows: `.zip` with `.exe`
    - Linux: `.tar.gz`
    - macOS: `.tar.gz` (both architectures)
  - Generates `SHA256SUMS` file
  - Optional: Creates `.msi` for Windows (via WiX), `.dmg` for macOS (via create-dmg)

#### 2.3 Implement xtask Task Modules
- [ ] `xtask/src/tasks/compile.rs` - Compile orchestration
- [ ] `xtask/src/tasks/configure.rs` - Product configuration generation
- [ ] `xtask/src/tasks/bundle.rs` - Platform bundling logic
- [ ] `xtask/src/tasks/package.rs` - Archive creation and checksums
- [ ] `xtask/src/tasks/sign.rs` - Code signing orchestration
- [ ] `xtask/src/tasks/ci.rs` - CI-specific helpers

#### 2.4 Add Build Scripts to Root package.json (Optional - for VS Code Extension)
- [ ] Create minimal `package.json` with scripts delegating to cargo-make:
  - `"compile:romduol-core": "cargo make compile:romduol-core"`
  - `"configure:product": "cargo make configure:product"`
  - `"bundle:romduol-core": "cargo make bundle:romduol-core"`
  - `"package:romduol": "cargo make package:romduol"`

---

### 3. CI Pipeline (GitHub Actions)

#### 3.1 Create `.github/workflows/ci.yml`
- [ ] **Matrix Strategy** (4 targets):
  - `ubuntu-latest` (x86_64-linux-gnu)
  - `windows-latest` (x86_64-pc-windows-msvc)
  - `macos-latest` (x86_64-apple-darwin - Intel)
  - `macos-arm64` (aarch64-apple-darwin - Apple Silicon) - requires `macos-14` or `macos-15` runner
- [ ] **Job: Build & Test**
  - Checkout with submodules (if any)
  - Install Rust toolchain (stable, pinned via `rust-toolchain.toml`)
  - Cache: `~/.cargo/bin`, `~/.cargo/registry/index`, `~/.cargo/registry/cache`, `target/`
  - Run: `cargo check --workspace`, `cargo test --workspace`, `cargo clippy --workspace -D warnings`
  - Run: `cargo make compile:romduol-core`
- [ ] **Job: Bundle** (needs: Build & Test)
  - Matrix: same 4 targets
  - Run: `cargo make configure:product`
  - Run: `cargo make bundle:romduol-core`
  - Upload bundle artifacts with retention
- [ ] **Job: Package** (needs: Bundle)
  - Matrix: same 4 targets
  - Run: `cargo make package:romduol`
  - Upload package artifacts (`.zip`, `.tar.gz`, `SHA256SUMS`)

#### 3.2 Create `.github/workflows/release.yml`
- [ ] Trigger: `push` to tags matching `v*`
- [ ] Reuse matrix from CI
- [ ] **Job: Sign & Package** (needs: CI passes)
  - Download bundle artifacts
  - Run code signing (see Section 4)
  - Run: `cargo make package:romduol`
  - Create GitHub Release with assets
  - Generate release notes from CHANGELOG.md or commit messages

#### 3.3 Create `rust-toolchain.toml`
- [ ] Pin stable toolchain: `channel = "stable"`, `date = "2024-XX-XX"` (recent)
- [ ] Components: `rustfmt`, `clippy`
- [ ] Targets: `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`

#### 3.4 Create `.github/dependabot.yml`
- [ ] Weekly Cargo dependency updates
- [ ] GitHub Actions updates

---

### 4. Code Signing Setup

#### 4.1 Windows Code Signing (Authenticode)
- [ ] **Prerequisites**:
  - EV Code Signing Certificate (`.pfx`) stored in Azure Key Vault / GitHub Secrets
  - `signtool.exe` (Windows SDK) or `osslsigncode` (cross-platform)
- [ ] **Implementation**:
  - [ ] Add `sign:windows` task in cargo-make/xtask
  - [ ] Use `osslsigncode` for cross-platform signing on CI
  - [ ] Timestamp server: `http://timestamp.sectigo.com` or `http://timestamp.digicert.com`
  - [ ] Verify signature: `osslsigncode verify romduol-sidecar.exe`
- [ ] **GitHub Secrets**:
  - `WINDOWS_CERT_PFX_BASE64` - base64 encoded .pfx
  - `WINDOWS_CERT_PASSWORD` - certificate password

#### 4.2 macOS Code Signing & Notarization
- [ ] **Prerequisites**:
  - Apple Developer ID Application Certificate
  - App-Specific Password for notarytool
  - Team ID
- [ ] **Implementation**:
  - [ ] Add `sign:macos` task
  - [ ] Sign binary: `codesign --sign "Developer ID Application: <Name> (TeamID)" --timestamp --options runtime romduol-sidecar`
  - [ ] Create DMG for notarization (or zip)
  - [ ] Notarize: `xcrun notarytool submit --apple-id <id> --team-id <team> --password <app-pwd> --wait romduol-sidecar.dmg`
  - [ ] Staple: `xcrun stapler staple romduol-sidecar`
- [ ] **GitHub Secrets**:
  - `MACOS_CERT_P12_BASE64` - base64 encoded .p12
  - `MACOS_CERT_PASSWORD` - certificate password
  - `MACOS_APPLE_ID` - Apple ID email
  - `MACOS_TEAM_ID` - Team ID
  - `MACOS_APP_PASSWORD` - App-specific password

#### 4.3 Linux (Optional - AppImage / Flatpak)
- [ ] [ ] Add `sign:linux` task (GPG signing for packages)
- [ ] [ ] GPG key in GitHub Secrets: `LINUX_GPG_PRIVATE_KEY`, `LINUX_GPG_PASSPHRASE`

#### 4.4 Integrate Signing into Package Task
- [ ] Modify `package:romduol` to conditionally sign based on platform and secrets availability
- [ ] Add `--sign` flag to package task for local signing
- [ ] Verify signatures post-package

---

### 5. Version Management & Release Automation

#### 5.1 Version Bumping
- [ ] Add `version:bump` task (patch/minor/major)
- [ ] Updates `Cargo.toml` workspace.package.version
- [ ] Updates `package.json` if exists
- [ ] Creates git commit + tag

#### 5.2 Changelog Generation
- [ ] Add `changelog:generate` task
- [ ] Parse conventional commits since last tag
- [ ] Output to `CHANGELOG.md`

---

### 6. Local Development Experience

#### 6.1 Add Justfile / Makefile (Alternative to cargo-make)
- [ ] Create `Justfile` with common commands:
  - `just build` - cargo build --release
  - `just test` - cargo test --workspace
  - `just lint` - cargo clippy --workspace -D warnings
  - `just fmt` - cargo fmt --all
  - `just bundle` - cargo make bundle:romduol-core
  - `just package` - cargo make package:romduol

#### 6.2 IDE Integration (VS Code)
- [ ] Create `.vscode/tasks.json` with cargo-make tasks
- [ ] Create `.vscode/launch.json` for debugging sidecar

---

### 7. Verification & Testing

#### 7.1 Smoke Tests
- [ ] Verify binary runs on all 4 platforms: `./romduol-sidecar --help`
- [ ] Verify IPC server starts: `./romduol-sidecar serve` (background, then kill)
- [ ] Verify database init: `./romduol-sidecar init-db`

#### 7.2 Bundle Verification
- [ ] Verify bundle contains: binary, migrations/, configs/
- [ ] Verify archive extracts correctly
- [ ] Verify SHA256SUMS match

#### 7.3 Signature Verification
- [ ] Windows: `osslsigncode verify romduol-sidecar.exe`
- [ ] macOS: `codesign -dv romduol-sidecar` && `spctl -a -v romduol-sidecar`
- [ ] Linux: `gpg --verify romduol-sidecar.sig romduol-sidecar`

---

## Acceptance Criteria

| Task | Criteria |
|------|----------|
| `compile:romduol-core` | Produces `target/release/romduol-sidecar` (or `.exe`) on all 4 platforms |
| `configure:product` | Generates `product.json` with version, commit, timestamp, rustc |
| `bundle:romduol-core` | Creates platform-specific bundle with binary + assets |
| `package:romduol` | Creates `.zip`/`.tar.gz` + `SHA256SUMS` for all 4 platforms |
| CI Pipeline | All 4 matrix jobs pass: build, test, lint, bundle, package |
| Code Signing | Windows: Authenticode signed + timestamped; macOS: Signed + Notarized + Stapled |
| Release | Tag push triggers signed release with assets on GitHub Releases |

---

## Dependencies & Prerequisites

| Dependency | Purpose | Source |
|------------|---------|--------|
| `cargo-make` | Task runner | crates.io |
| `osslsigncode` | Windows signing on Linux/macOS CI | apt/brew |
| `create-dmg` | macOS DMG creation | cargo install |
| `WiX Toolset` | Windows MSI creation (optional) | GitHub Actions `setup-msbuild` |
| Apple Certificates | macOS signing/notarization | Apple Developer Program |
| EV Code Signing Cert | Windows signing | DigiCert/Sectigo/GlobalSign |

---

## Timeline Estimate

| Phase | Tasks | Estimate |
|-------|-------|----------|
| Documentation | 1.1 - 1.3 | 1 day |
| xtask/cargo-make Setup | 2.1 - 2.4 | 2 days |
| CI Pipeline | 3.1 - 3.4 | 2 days |
| Code Signing | 4.1 - 4.4 | 3 days (cert procurement) |
| Version/Release | 5.1 - 5.2 | 1 day |
| Local DX | 6.1 - 6.2 | 0.5 day |
| Verification | 7.1 - 7.3 | 1 day |
| **Total** | | **~10.5 days** |

---

## Notes

- The project currently has no Node.js/gulp setup - using native Rust tooling (cargo-make/xtask) avoids additional runtime dependencies
- GitHub Actions macOS runners: `macos-latest` (Intel), `macos-14` or `macos-15` (Apple Silicon via `runs-on: [macos-14, arm64]` or self-hosted)
- Code signing certificates must be procured before CI signing can work - budget for EV cert (~$300-500/yr) and Apple Developer Program ($99/yr)
- Consider `cargo-dist` as alternative for automated releases (generates installers, Homebrew, etc.) - evaluate in Phase 2