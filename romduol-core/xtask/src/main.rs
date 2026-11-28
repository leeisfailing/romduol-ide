//! Romduol xtask - Build task runner for Romduol IDE
//!
//! Provides tasks:
//! - compile:romduol-core - Build release binary
//! - configure:product - Generate product.json with build metadata
//! - bundle:romduol-core - Create platform-specific bundle
//! - package:romduol - Create distributable archives + checksums

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Parser, Debug)]
#[command(name = "romduol-xtask", version, about = "Romduol IDE build tasks")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Compile romduol-core release binary
    #[command(name = "compile:romduol-core")]
    CompileRomduolCore,
    /// Generate product.json with version, commit hash, build timestamp
    #[command(name = "configure:product")]
    ConfigureProduct,
    /// Create platform-specific bundle with binary + assets
    #[command(name = "bundle:romduol-core")]
    BundleRomduolCore,
    /// Create distributable archives (.zip/.tar.gz) + SHA256SUMS
    #[command(name = "package:romduol")]
    PackageRomduol,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::CompileRomduolCore => compile_romduol_core(),
        Commands::ConfigureProduct => configure_product(),
        Commands::BundleRomduolCore => bundle_romduol_core(),
        Commands::PackageRomduol => package_romduol(),
    }
}

fn compile_romduol_core() -> Result<()> {
    println!("🔨 Compiling romduol-core (release)...");
    let status = Command::new("cargo")
        .args(["build", "--release", "--bin", "romduol-sidecar", "--workspace"])
        .status()
        .context("Failed to execute cargo build")?;

    if !status.success() {
        anyhow::bail!("cargo build failed with exit code: {}", status);
    }

    let binary_path = if cfg!(windows) {
        "target/release/romduol-sidecar.exe"
    } else {
        "target/release/romduol-sidecar"
    };

    println!("✅ Binary built at: {}", binary_path);
    Ok(())
}

fn configure_product() -> Result<()> {
    println!("📝 Generating product.json...");

    // Read version from workspace Cargo.toml
    let workspace_cargo = std::fs::read_to_string("Cargo.toml")
        .context("Failed to read Cargo.toml")?;
    let version = extract_workspace_version(&workspace_cargo)
        .context("Failed to extract workspace version")?;

    // Get git commit hash
    let commit_hash = get_git_commit_hash()
        .unwrap_or_else(|_| "unknown".to_string());

    // Get rustc version
    let rustc_version = get_rustc_version()
        .unwrap_or_else(|_| "unknown".to_string());

    // Build timestamp
    let build_timestamp = chrono::Utc::now().to_rfc3339();

    // Platform detection
    let target_triple = get_target_triple();

    let product_json = serde_json::json!({
        "name": "romduol",
        "version": version,
        "commit": commit_hash,
        "build_timestamp": build_timestamp,
        "rustc_version": rustc_version,
        "target_triple": target_triple,
        "binary_name": if cfg!(windows) { "romduol-sidecar.exe" } else { "romduol-sidecar" },
    });

    std::fs::write("product.json", serde_json::to_string_pretty(&product_json)?)
        .context("Failed to write product.json")?;

    println!("✅ product.json generated");
    println!("{}", serde_json::to_string_pretty(&product_json)?);
    Ok(())
}

fn bundle_romduol_core() -> Result<()> {
    println!("📦 Creating platform bundle...");

    // Ensure product.json exists
    if !Path::new("product.json").exists() {
        println!("⚠️  product.json not found, generating...");
        configure_product()?;
    }

    let product: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("product.json").context("Failed to read product.json")?
    )?;

    let version = product["version"].as_str().unwrap_or("0.1.0");
    let target_triple = product["target_triple"].as_str().unwrap_or(get_target_triple());
    let binary_name = product["binary_name"].as_str().unwrap_or(if cfg!(windows) { "romduol-sidecar.exe" } else { "romduol-sidecar" });

    let bundle_name = format!("romduol-sidecar-{}-{}", version, target_triple);
    let bundle_dir = PathBuf::from("dist").join(&bundle_name);

    // Clean and create bundle directory
    if bundle_dir.exists() {
        std::fs::remove_dir_all(&bundle_dir).context("Failed to clean bundle dir")?;
    }
    std::fs::create_dir_all(&bundle_dir).context("Failed to create bundle dir")?;

    // Copy binary
    let binary_src = PathBuf::from("target/release").join(binary_name);
    let binary_dst = bundle_dir.join(binary_name);
    std::fs::copy(&binary_src, &binary_dst)
        .with_context(|| format!("Failed to copy binary from {:?} to {:?}", binary_src, binary_dst))?;

    // Copy migrations
    let migrations_src = PathBuf::from("crates/romduol-store/migrations");
    if migrations_src.exists() {
        let migrations_dst = bundle_dir.join("migrations");
        copy_dir(&migrations_src, &migrations_dst)
            .context("Failed to copy migrations")?;
    }

    // Copy product.json to bundle
    std::fs::copy("product.json", bundle_dir.join("product.json"))
        .context("Failed to copy product.json to bundle")?;

    // Make binary executable on Unix
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&binary_dst)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&binary_dst, perms)?;
    }

    println!("✅ Bundle created at: {:?}", bundle_dir);
    Ok(())
}

fn package_romduol() -> Result<()> {
    println!("📦 Creating distributable packages...");

    // Ensure bundle exists
    let dist_dir = PathBuf::from("dist");
    if !dist_dir.exists() {
        println!("⚠️  No bundles found, running bundle task first...");
        bundle_romduol_core()?;
    }

    let entries: Vec<_> = std::fs::read_dir(&dist_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .collect();

    if entries.is_empty() {
        anyhow::bail!("No bundles found in dist/");
    }

    let mut checksums = Vec::new();

    for entry in entries {
        let bundle_path = entry.path();
        let bundle_name = bundle_path.file_name().unwrap().to_string_lossy();

        // Create archive based on platform
        let archive_name = if cfg!(windows) {
            format!("{}.zip", bundle_name)
        } else {
            format!("{}.tar.gz", bundle_name)
        };

        let archive_path = dist_dir.join(&archive_name);

        if cfg!(windows) {
            create_zip(&bundle_path, &archive_path)?;
        } else {
            create_tar_gz(&bundle_path, &archive_path)?;
        }

        // Calculate SHA256
        let sha256 = calculate_sha256(&archive_path)?;
        checksums.push(format!("{}  {}", sha256, archive_name));
        println!("✅ Created: {} (SHA256: {})", archive_name, sha256);
    }

    // Write SHA256SUMS
    let sums_content = checksums.join("\n") + "\n";
    std::fs::write(dist_dir.join("SHA256SUMS"), sums_content)
        .context("Failed to write SHA256SUMS")?;

    println!("✅ Packages created in dist/");
    Ok(())
}

fn extract_workspace_version(cargo_toml: &str) -> Result<String> {
    for line in cargo_toml.lines() {
        let line = line.trim();
        if line.starts_with("version") && line.contains("workspace.package.version") {
            // This is a reference, look for the actual version
        } else if line.starts_with("version =") && !line.contains("workspace") {
            let version = line.split('=').nth(1).unwrap_or("").trim().trim_matches('"');
            return Ok(version.to_string());
        }
    }
    // Fallback: look in [workspace.package]
    let in_workspace = cargo_toml.split("[workspace.package]").nth(1).unwrap_or("");
    for line in in_workspace.lines() {
        if line.trim().starts_with("version =") {
            let version = line.split('=').nth(1).unwrap_or("").trim().trim_matches('"');
            return Ok(version.to_string());
        }
    }
    Ok("0.1.0".to_string())
}

fn get_git_commit_hash() -> Result<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn get_rustc_version() -> Result<String> {
    let output = Command::new("rustc")
        .args(["--version"])
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn get_target_triple() -> String {
    // Try to get from rustc
    if let Ok(output) = Command::new("rustc").args(["-vV"]).output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if line.starts_with("host: ") {
                return line.trim_start_matches("host: ").to_string();
            }
        }
    }
    // Fallback
    if cfg!(target_os = "windows") {
        "x86_64-pc-windows-msvc".to_string()
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "aarch64-apple-darwin".to_string()
        } else {
            "x86_64-apple-darwin".to_string()
        }
    } else {
        "x86_64-unknown-linux-gnu".to_string()
    }
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn create_zip(src_dir: &Path, dst_zip: &Path) -> Result<()> {
    use std::fs::File;
    use zip::write::FileOptions;

    let file = File::create(dst_zip)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let src_dir = std::fs::canonicalize(src_dir)?;
    let prefix = src_dir.file_name().unwrap().to_string_lossy().to_string() + "/";

    for entry in walkdir::WalkDir::new(&src_dir) {
        let entry = entry?;
        let path = entry.path();
        let name = path.strip_prefix(&src_dir)?.to_string_lossy().to_string();

        if path.is_file() {
            zip.start_file(&format!("{}{}", prefix, name), options)?;
            let mut f = File::open(path)?;
            std::io::copy(&mut f, &mut zip)?;
        } else if path.is_dir() {
            zip.add_directory(&format!("{}{}/", prefix, name), options)?;
        }
    }
    zip.finish()?;
    Ok(())
}

fn create_tar_gz(src_dir: &Path, dst_tar_gz: &Path) -> Result<()> {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::fs::File;
    use tar::Builder;

    let file = File::create(dst_tar_gz)?;
    let encoder = GzEncoder::new(file, Compression::default());
    let mut tar = Builder::new(encoder);

    let src_dir = std::fs::canonicalize(src_dir)?;
    let prefix = src_dir.file_name().unwrap().to_string_lossy().to_string();

    tar.append_dir_all(&prefix, &src_dir)?;
    tar.finish()?;
    Ok(())
}

fn calculate_sha256(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}