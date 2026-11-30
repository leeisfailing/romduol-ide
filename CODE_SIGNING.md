# Code Signing Setup for Romduol IDE

This document describes how to set up code signing for Romduol IDE releases across all platforms.

## Overview

Code signing ensures users can verify that Romduol IDE binaries:
1. Come from the official Romduol team
2. Haven't been tampered with since signing
3. Are trustworthy for OS security features (Gatekeeper, SmartScreen, etc.)

## Signing Strategy

### 1. Artifact Signing (Cross-platform)
All release artifacts are signed using **cosign** (Sigstore):
- Generates `.sig` signature files for each binary
- Verifiable without platform-specific tooling
- Works with GitHub Actions keyless signing

### 2. Platform-specific Code Signing
- **Windows**: Authenticode signing with EV certificate (for SmartScreen reputation)
- **macOS**: Developer ID Application certificate + Notarization (for Gatekeeper)
- **Linux**: GPG signing + AppImage signing (for package managers)

## Setup Instructions

### GitHub Actions Keyless Signing (Recommended)

Using Sigstore's keyless signing with GitHub OIDC:

1. **Enable OIDC in GitHub Actions** (already configured in release.yml)

2. **Install cosign** (already in workflow):
```yaml
- name: Install cosign
  uses: sigstore/cosign-installer@v3
```

3. **Sign artifacts**:
```yaml
- name: Sign artifacts
  env:
    COSIGN_YES: true
  run: |
    for file in artifacts/romduol-sidecar-*; do
      cosign sign-blob --yes --output-signature "${file}.sig" "$file"
    done
```

4. **Verify signatures** (in updater):
```bash
cosign verify-blob --signature file.sig --certificate file.crt file
```

### Windows: Authenticode Signing

**Prerequisites:**
- EV Code Signing Certificate (from DigiCert, Sectigo, GlobalSign, etc.)
- Hardware token (YubiKey, etc.) or Azure Key Vault
- `signtool.exe` (Windows SDK)

**GitHub Actions setup:**
```yaml
- name: Sign Windows binary
  if: runner.os == 'Windows'
  env:
    CERT_PFX_BASE64: ${{ secrets.WINDOWS_CERT_PFX }}
    CERT_PASSWORD: ${{ secrets.WINDOWS_CERT_PASSWORD }}
  run: |
    # Decode certificate
    echo $CERT_PFX_BASE64 | base64 -d > cert.pfx
    
    # Sign
    signtool sign /f cert.pfx /p $CERT_PASSWORD /tr http://timestamp.digicert.com /td sha256 /fd sha256 artifacts/romduol-sidecar-windows-x86_64.exe
    
    # Verify
    signtool verify /pa /v artifacts/romduol-sidecar-windows-x86_64.exe
```

**Certificate storage options:**
1. **GitHub Secrets** (PFX base64 encoded) - Simple but less secure
2. **Azure Key Vault** - Better, integrates with `signtool` via Azure SignTool
3. **Hardware token** - Most secure, requires self-hosted runner

### macOS: Developer ID + Notarization

**Prerequisites:**
- Apple Developer Program membership ($99/year)
- Developer ID Application certificate
- App-specific password for notarization

**GitHub Actions setup:**
```yaml
- name: Sign and notarize macOS binary
  if: runner.os == 'macOS'
  env:
    APPLE_CERTIFICATE_BASE64: ${{ secrets.APPLE_CERTIFICATE }}
    APPLE_CERTIFICATE_PASSWORD: ${{ secrets.APPLE_CERT_PASSWORD }}
    APPLE_ID: ${{ secrets.APPLE_ID }}
    APPLE_TEAM_ID: ${{ secrets.APPLE_TEAM_ID }}
    APPLE_APP_PASSWORD: ${{ secrets.APPLE_APP_PASSWORD }}
  run: |
    # Import certificate
    echo $APPLE_CERTIFICATE_BASE64 | base64 -d > cert.p12
    security create-keychain -p "" build.keychain
    security import cert.p12 -k build.keychain -P $APPLE_CERTIFICATE_PASSWORD -T /usr/bin/codesign
    security set-key-partition-list -S apple-tool:,apple: -s -k "" build.keychain
    
    # Sign
    codesign --force --options runtime --sign "Developer ID Application: Your Name (TEAM_ID)" artifacts/romduol-sidecar-macos-x86_64
    
    # Notarize
    xcrun notarytool submit artifacts/romduol-sidecar-macos-x86_64 \
      --apple-id $APPLE_ID \
      --team-id $APPLE_TEAM_ID \
      --password $APPLE_APP_PASSWORD \
      --wait
    
    # Staple
    xcrun stapler staple artifacts/romduol-sidecar-macos-x86_64
```

**Note for App bundles (.app):**
```bash
codesign --force --options runtime --entitlements entitlements.plist \
  --sign "Developer ID Application: Your Name (TEAM_ID)" \
  Romduol.app
```

### Linux: GPG + AppImage Signing

**Prerequisites:**
- GPG key pair (subkeys for signing)
- Public key published to keyservers

**GitHub Actions setup:**
```yaml
- name: Sign Linux artifacts with GPG
  if: runner.os == 'Linux'
  env:
    GPG_PRIVATE_KEY: ${{ secrets.GPG_PRIVATE_KEY }}
    GPG_PASSPHRASE: ${{ secrets.GPG_PASSPHRASE }}
  run: |
    echo $GPG_PRIVATE_KEY | gpg --import --batch --yes
    for file in artifacts/romduol-sidecar-linux-*; do
      gpg --armor --detach-sign --output "${file}.asc" "$file"
    done
```

**AppImage signing (if using AppImage):**
```bash
# AppImage includes its own signing mechanism
appimage-sign --sign --key ~/.gnupg/secring.gpg Romduol-x86_64.AppImage
```

## Verification in Updater

The Romduol updater verifies signatures using cosign (cross-platform):

```rust
// In updater.rs verify_asset()
async fn verify_signature(&self, file: &Path, sig_path: &Path, cert_path: &Path) -> Result<()> {
    let output = tokio::process::Command::new("cosign")
        .args([
            "verify-blob",
            "--signature", sig_path.to_str().unwrap(),
            "--certificate", cert_path.to_str().unwrap(),
            file.to_str().unwrap(),
        ])
        .output()
        .await?;

    if !output.status.success() {
        anyhow::bail!("Signature verification failed: {}", String::from_utf8_lossy(&output.stderr));
    }
    Ok(())
}
```

## Certificate Management

### Rotation Schedule
- **EV certificates**: 1-2 years (per CA policy)
- **Developer ID**: Annual (Apple Developer renewal)
- **GPG keys**: Rotate subkeys annually, master key offline

### Emergency Revocation
1. Revoke compromised certificates immediately
2. Publish new public keys
3. Release emergency update with new signatures
4. Communicate to users via release notes and in-app notification

## Testing Signatures Locally

```bash
# Test cosign verification
cosign verify-blob --signature romduol-sidecar-linux-x86_64.sig \
  --certificate romduol-sidecar-linux-x86_64.crt \
  romduol-sidecar-linux-x86_64

# Test Windows signature
signtool verify /pa /v romduol-sidecar-windows-x86_64.exe

# Test macOS signature
codesign --verify --deep --strict --verbose=2 romduol-sidecar-macos-x86_64
spctl --assess --type execute --verbose romduol-sidecar-macos-x86_64

# Test GPG signature
gpg --verify romduol-sidecar-linux-x86_64.asc romduol-sidecar-linux-x86_64
```

## Troubleshooting

### Common Issues

| Issue | Solution |
|-------|----------|
| `cosign: not found` | Install cosign: `go install github.com/sigstore/cosign/v2/cmd/cosign@latest` |
| `signtool: command not found` | Install Windows SDK, add to PATH |
| `codesign: certificate not found` | Import cert to keychain, check keychain partition list |
| `notarytool: authentication failed` | Verify Apple ID, team ID, app-specific password |
| `gpg: signing failed` | Check passphrase, key permissions, agent running |

### Debug Commands

```bash
# Check certificate details
openssl pkcs12 -info -in cert.pfx -nodes

# Check macOS code signature
codesign -dv --verbose=4 Romduol.app

# Check notarization status
xcrun notarytool log --apple-id $APPLE_ID --team-id $TEAM_ID --password $APP_PASSWORD <submission-id>
```

## Security Best Practices

1. **Never commit private keys** - Use GitHub Secrets or external secret management
2. **Use hardware tokens** for production signing keys
3. **Enable timestamping** - Signatures remain valid after cert expiry
4. **Monitor certificate expiry** - Set up alerts 30 days before expiry
5. **Use separate keys** per platform/environment
6. **Audit signatures** in CI before release
7. **Pin cosign version** in workflow for reproducibility

## Resources

- [Sigstore/cosign docs](https://docs.sigstore.dev/cosign/overview/)
- [Microsoft Authenticode](https://learn.microsoft.com/en-us/windows/win32/seccrypto/authenticode)
- [Apple Code Signing](https://developer.apple.com/documentation/security/code_signing_services)
- [GPG Signing](https://www.gnupg.org/documentation/)
- [GitHub Actions OIDC](https://docs.github.com/en/actions/deployment/security-hardening-your-deployments/about-security-hardening-with-openid-connect)