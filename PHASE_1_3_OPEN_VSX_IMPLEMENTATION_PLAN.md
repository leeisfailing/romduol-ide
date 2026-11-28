# Phase 1.3 Open VSX Implementation Plan

**Reference**: MARKETPLACE.md §1-4, ADR-008 (ADRS.md)
**Target**: Romduol IDE (VS Code fork) + romduol-core Rust sidecar
**Status**: Planning - Awaiting Implementation

---

## Overview

This plan covers the implementation of Open VSX marketplace integration for Romduol IDE, including:
1. **ExtensionGalleryService** modification for Open VSX endpoints
2. **VSIX signature verification** (Open VSX root + Romduol root certificates)
3. **Private registry aggregation** with priority-based fallback

---

## Task List

### Phase 1.3.1: ExtensionGalleryService - Open VSX Endpoints

#### 1.1 Product Configuration
- [ ] **1.1.1** Update `product.json` with Open VSX gallery URLs
  - `serviceUrl`: `https://open-vsx.org/vscode/gallery`
  - `itemUrl`: `https://open-vsx.org/vscode/item`
  - `cacheUrl`: `https://open-vsx.org/vscode/gallery/-/cache`
  - `recommendationsUrl`: `https://open-vsx.org/api/recommendations`
  - `publisherUrl`: `https://open-vsx.org/vscode/publisher`
  - Remove all Microsoft Marketplace URLs

#### 1.2 ExtensionGalleryService Implementation
- [ ] **1.2.1** Create `RomduolExtensionGalleryService` class implementing `IExtensionGalleryService`
  - Location: `src/vs/platform/extensionManagement/common/extensionGalleryService.ts`
  - Inject `IProductService` to read gallery URLs from product.json
  - Implement `query(filters: ExtensionQueryFilter[]): Promise<IGalleryExtension[]>`
  - Implement `download(extension: IGalleryExtension): Promise<VSIX>`
  - Implement `getRecommendations(extensionIds: string[]): Promise<IGalleryExtension[]>`

- [ ] **1.2.2** Implement Open VSX API request/response handling
  - POST `/extensionquery` with filters, assetTypes, flags
  - Parse `ExtensionQueryResult` response format
  - Map Open VSX fields to `IGalleryExtension` interface
  - Handle pagination (Open VSX uses `pageNumber`/`pageSize`)

- [ ] **1.2.3** Implement download flow with streaming
  - Construct download URL: `${itemUrl}/${publisher}/${name}/${version}/vspackage`
  - Stream VSIX download with progress reporting
  - Integrate with signature verification (Task 1.3.2)
  - Handle rate limiting (Open VSX: 60 req/min)

- [ ] **1.2.4** Cache integration
  - Download and parse search index cache from `cacheUrl`
  - Implement local cache invalidation (TTL: 24h)
  - Fallback to live query when cache stale

#### 1.3 Service Registration
- [ ] **1.3.1** Register `RomduolExtensionGalleryService` in `extensionManagement.contribution.ts`
- [ ] **1.3.2** Replace Microsoft `ExtensionGalleryService` binding
- [ ] **1.3.3** Add unit tests for query/download flows

---

### Phase 1.3.2: VSIX Signature Verification

#### 2.1 Certificate Infrastructure
- [ ] **2.1.1** Create certificate bundle resource
  - Location: `resources/certificates/`
  - `open-vsx-root.pem` - Open VSX root CA certificate
  - `romduol-root.pem` - Romduol root CA certificate
  - Include in build output via `gulp copy:certificates`

- [ ] **2.1.2** Implement certificate loading utility
  - Location: `src/vs/platform/extensionManagement/common/certificateStore.ts`
  - Load PEM certificates at startup
  - Parse X.509 certificates using `node:crypto` or `forge`
  - Cache parsed certificates in memory

#### 2.2 VSIX Signature Parser
- [ ] **2.2.1** Create `VSIXSignature` interface (MARKETPLACE.md §2.2)
  ```typescript
  interface VSIXSignature {
      algorithm: 'sha256' | 'sha512';
      signature: string;          // Base64
      certificate: string;        // PEM format
      timestamp: number;
  }
  ```

- [ ] **2.2.2** Implement `.vsixsig` sidecar parser
  - Location: `src/vs/platform/extensionManagement/common/vsixSignatureParser.ts`
  - Download `.vsixsig` alongside VSIX from Open VSX
  - Parse JSON signature format
  - Extract certificate chain

- [ ] **2.2.3** Implement embedded signature extractor
  - Parse VSIX package (ZIP format)
  - Look for `extension.vsixmanifest` signature field
  - Extract embedded certificate if present

#### 2.3 Verification Engine
- [ ] **2.3.1** Create `VSIXVerifier` class (MARKETPLACE.md §2.2)
  - Location: `src/vs/platform/extensionManagement/common/vsixVerifier.ts`
  - Method: `verify(vsixPath: string, metadata: IGalleryExtension): Promise<VerificationResult>`

- [ ] **2.3.2** Implement certificate chain verification
  - Build chain from leaf to root
  - Verify against trusted roots (Open VSX + Romduol)
  - Check validity period, key usage, basic constraints
  - Reject self-signed unless explicitly trusted

- [ ] **2.3.3** Implement signature verification
  - Compute hash of VSIX file (SHA-256/SHA-512 per signature)
  - Verify RSA/ECDSA signature using certificate public key
  - Constant-time comparison to prevent timing attacks

- [ ] **2.3.4** Implement metadata binding verification
  - Verify publisher in certificate matches extension publisher
  - Verify extension name/version in certificate matches metadata
  - Prevent package substitution attacks

#### 2.5 Verification Policy
- [ ] **2.4.1** Implement verification result enum
  ```typescript
  enum VerificationStatus {
      TRUSTED,           // Valid signature from trusted root
      UNTRUSTED_ROOT,    // Valid signature but unknown root
      INVALID_SIGNATURE, // Signature verification failed
      NO_SIGNATURE,      // No signature found
      METADATA_MISMATCH, // Signature valid but metadata doesn't match
  }
  ```

- [ ] **2.4.2** Implement policy enforcement
  - `strict`: Block INVALID_SIGNATURE, UNTRUSTED_ROOT, NO_SIGNATURE
  - `warn`: Allow but show warning for UNTRUSTED_ROOT, NO_SIGNATURE
  - `permissive`: Allow all, log verification status
  - Configurable via `romduol.marketplace.signatureVerification` setting

#### 2.5 Integration with Download Flow
- [ ] **2.5.1** Hook verifier into `ExtensionGalleryService.download()`
- [ ] **2.5.2** Show verification status in Extension Details view
- [ ] **2.5.3** Add "Install Anyway" override for warnings (with confirmation)
- [ ] **2.5.4** Log verification results to activity log

---

### Phase 1.3.3: Private Registry Aggregation

#### 3.1 Registry Configuration Model
- [ ] **3.1.1** Define `IRegistryConfig` interface (MARKETPLACE.md §4.1)
  ```typescript
  interface IRegistryConfig {
      name: string;
      url: string;           // Gallery service URL
      itemUrl: string;       // Download/item URL
      cacheUrl?: string;     // Optional cache URL
      auth?: AuthConfig;     // Bearer token, basic, etc.
      priority: number;      // Lower = higher priority
      enabled: boolean;
      verifySignatures: boolean;
      trustedRoots?: string[]; // Additional root certs (PEM paths)
  }
  ```

- [ ] **3.1.2** Add configuration schema to `package.json` (configuration contribution)
  - Setting: `romduol.marketplace.registries`
  - Support environment variable substitution `${env:VAR}`
  - Support secret references `${secret:key}`

#### 3.2 Registry Abstraction
- [ ] **3.2.1** Create `IExtensionRegistry` interface
  ```typescript
  interface IExtensionRegistry {
      readonly config: IRegistryConfig;
      query(filters: ExtensionQueryFilter[]): Promise<IGalleryExtension[]>;
      download(extension: IGalleryExtension): Promise<VSIX>;
      hasExtension(extension: IGalleryExtension): boolean;
      getRecommendations(ids: string[]): Promise<IGalleryExtension[]>;
  }
  ```

- [ ] **3.2.2** Implement `OpenVSXRegistry` class
  - Extends base registry with Open VSX-specific endpoints
  - Handles Open VSX authentication (PAT, GitHub OAuth)
  - Implements `.vsixsig` download and verification

- [ ] **3.2.3** Implement `PrivateRegistry` class
  - Generic Open VSX-compatible registry implementation
  - Supports custom authentication (Bearer, Basic, mTLS)
  - Loads custom trusted roots from config

#### 3.3 Registry Aggregator
- [ ] **3.3.1** Create `RegistryAggregator` class (MARKETPLACE.md §4.2)
  - Location: `src/vs/platform/extensionManagement/common/registryAggregator.ts`
  - Initialize registries from configuration sorted by priority

- [ ] **3.3.2** Implement aggregated query
  - Parallel query to all enabled registries
  - Deduplicate by `publisher.name@version`
  - Merge results preserving highest-priority source
  - Sort by: registry priority → relevance score → install count

- [ ] **3.3.3** Implement aggregated download with fallback
  - Try registries in priority order
  - Skip registries that don't have the extension
  - On download failure, try next registry
  - Track source registry for verification context

- [ ] **3.3.4** Implement registry health checks
  - Periodic ping to each registry
  - Mark unhealthy registries as degraded
  - Auto-failover to next priority

#### 3.4 Service Integration
- [ ] **3.4.1** Replace `ExtensionGalleryService` with `RegistryAggregator` in DI
- [ ] **3.4.2** Update Extension Management UI to show registry source
- [ ] **3.4.3** Add "Registry" column to extension list view
- [ ] **3.4.4** Implement registry management commands
  - `Romduol: Add Private Registry`
  - `Romduol: Remove Registry`
  - `Romduol: Reorder Registries`

---

### Phase 1.3.4: Enterprise Features

#### 4.1 Self-Hosted Open VSX Support
- [ ] **4.1.1** Document self-hosted deployment (MARKETPLACE.md §4.3)
- [ ] **4.1.2** Add registry template for Open VSX self-hosted
- [ ] **4.1.3** Test with openvsx/registry Docker image

#### 4.2 Enterprise Root Certificates
- [ ] **4.2.1** Support custom root certificates per registry
- [ ] **4.2.2** Implement certificate rotation mechanism
- [ ] **4.2.3** Add CLI command for certificate management
  - `romduol cert add --registry <name> --cert <path>`
  - `romduol cert list --registry <name>`
  - `romduol cert rotate --registry <name>`

#### 4.3 Air-Gapped Support
- [ ] **4.3.1** Implement offline bundle creation (MARKETPLACE.md §12.2)
  - `romduol --create-offline-bundle --output <path>`
  - Include extensions, skills, signatures, manifest
- [ ] **4.3.2** Implement offline bundle installation
  - `romduol --install-offline-bundle <path>`
  - Verify all signatures during install
- [ ] **4.3.3** Test air-gapped deployment scenario

---

### Phase 1.3.5: Testing & Validation

#### 5.1 Unit Tests
- [ ] **5.1.1** Test `ExtensionGalleryService` query/download
- [ ] **5.1.2** Test `VSIXVerifier` with valid/invalid signatures
- [ ] **5.1.3** Test certificate chain verification
- [ ] **5.1.4** Test `RegistryAggregator` deduplication and fallback

#### 5.2 Integration Tests
- [ ] **5.2.1** End-to-end extension install from Open VSX
- [ ] **5.2.2** Extension install from private registry
- [ ] **5.2.3** Fallback from private to public registry
- [ ] **5.2.4** Signature verification failure handling

#### 5.3 Manual Verification
- [ ] **5.3.1** Verify Open VSX search returns results
- [ ] **5.3.2** Verify extension install/uninstall works
- [ ] **5.3.3** Verify VSIX signature verification (Open VSX + Romduol roots)
- [ ] **5.3.4** Verify private registry configuration functional
- [ ] **5.3.5** Verify built-in extensions load correctly

---

## Acceptance Criteria (from MARKETPLACE.md §14)

### Phase 1 (Core Marketplace) - MUST HAVE
- [ ] Open VSX search returns results
- [ ] Extension install/uninstall works
- [ ] VSIX signature verification (Open VSX + Romduol roots)
- [ ] Private registry configuration functional
- [ ] Built-in extensions load correctly

### Phase 2 (Skills Marketplace) - SHOULD HAVE
- [ ] Skill search (category filter) works
- [ ] Skill install → appears in Skills view
- [ ] Skill execution from marketplace skill
- [ ] SKILL.md validation on install

### Phase 3 (Enterprise) - NICE TO HAVE
- [ ] Multiple registry aggregation
- [ ] Priority-based fallback
- [ ] Air-gapped bundle install
- [ ] Enterprise root certificate config

### Phase 4 (Polish) - FUTURE
- [ ] Local recommendations engine
- [ ] Migration extension functional
- [ ] Offline mode fully working
- [ ] Performance: search < 500ms, install < 10s

---

## Dependencies

### External Dependencies
| Package | Purpose | Version |
|---------|---------|---------|
| `node-forge` or `node:crypto` | X.509 parsing, signature verification | Latest |
| `adm-zip` or `yauzl` | VSIX (ZIP) parsing | Latest |
| `axios` or `fetch` | HTTP requests to registries | Built-in |

### Internal Dependencies
- `romduol-types` - Shared types for extension metadata
- `romduol-store` - Persistence for registry config, installed extensions
- `romduol-core` - Sidecar for background download/verification (optional)

---

## File Structure (New Files)

```
src/vs/platform/extensionManagement/common/
├── extensionGalleryService.ts          # RomduolExtensionGalleryService
├── registryAggregator.ts               # RegistryAggregator
├── vsixVerifier.ts                     # VSIXVerifier
├── vsixSignatureParser.ts              # VSIXSignatureParser
├── certificateStore.ts                 # CertificateStore
├── registries/
│   ├── extensionRegistry.ts            # IExtensionRegistry interface
│   ├── openVSXRegistry.ts              # OpenVSXRegistry implementation
│   └── privateRegistry.ts              # PrivateRegistry implementation
└── models/
    ├── registryConfig.ts               # IRegistryConfig, AuthConfig
    └── verificationResult.ts           # VerificationResult, VerificationStatus

resources/certificates/
├── open-vsx-root.pem
└── romduol-root.pem

test/extensionManagement/
├── extensionGalleryService.test.ts
├── vsixVerifier.test.ts
├── registryAggregator.test.ts
└── fixtures/
    ├── valid.vsix
    ├── valid.vsixsig
    ├── invalid-signature.vsix
    └── no-signature.vsix
```

---

## Configuration Schema Addition

Add to `package.json` configuration contribution:

```json
{
  "configuration": {
    "properties": {
      "romduol.marketplace": {
        "type": "object",
        "properties": {
          "registries": {
            "type": "array",
            "items": {
              "type": "object",
              "properties": {
                "name": { "type": "string" },
                "url": { "type": "string", "format": "uri" },
                "itemUrl": { "type": "string", "format": "uri" },
                "cacheUrl": { "type": "string", "format": "uri" },
                "auth": {
                  "type": "object",
                  "properties": {
                    "type": { "enum": ["bearer", "basic", "mtls", "none"] },
                    "token": { "type": "string" },
                    "username": { "type": "string" },
                    "password": { "type": "string" },
                    "certPath": { "type": "string" },
                    "keyPath": { "type": "string" }
                  }
                },
                "priority": { "type": "number", "minimum": 1 },
                "enabled": { "type": "boolean", "default": true },
                "verifySignatures": { "type": "boolean", "default": true },
                "trustedRoots": { "type": "array", "items": { "type": "string" } }
              },
              "required": ["name", "url", "itemUrl", "priority"]
            },
            "default": [
              {
                "name": "Open VSX (Public)",
                "url": "https://open-vsx.org/vscode/gallery",
                "itemUrl": "https://open-vsx.org/vscode/item",
                "priority": 100
              }
            ]
          },
          "signatureVerification": {
            "type": "string",
            "enum": ["strict", "warn", "permissive"],
            "default": "warn",
            "description": "VSIX signature verification policy"
          },
          "allowPublicRegistry": {
            "type": "boolean",
            "default": true
          }
        }
      }
    }
  }
}
```

---

## Risks & Mitigations

| Risk | Impact | Mitigation |
|------|--------|------------|
| Open VSX API changes | Breaks search/install | Version detection, fallback to cache |
| Rate limiting | Failed installs | Exponential backoff, local cache |
| Certificate expiration | Verification failures | Auto-update via releases, monitoring |
| Private registry auth complexity | Config errors | Validation, test connection button |
| Large VSIX download timeout | Failed installs | Streaming, resumable downloads |

---

## Effort Estimate

| Task Group | Estimated Days |
|------------|----------------|
| 1.3.1 ExtensionGalleryService | 3-4 |
| 1.3.2 VSIX Signature Verification | 4-5 |
| 1.3.3 Private Registry Aggregation | 3-4 |
| 1.3.4 Enterprise Features | 2-3 |
| 1.3.5 Testing & Validation | 2-3 |
| **Total** | **14-19 days** |

---

## Next Steps

1. **Review & approve** this plan
2. **Set up TypeScript project** for Romduol IDE (VS Code fork)
3. **Implement in order**: 1.3.1 → 1.3.2 → 1.3.3 → 1.3.4 → 1.3.5
4. **Validate** against acceptance criteria
5. **Document** in MARKETPLACE.md as completed