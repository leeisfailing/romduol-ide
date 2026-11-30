//! Web Project Detection Service
//!
//! Automatically detects web development projects by scanning the workspace
//! for common web project indicators like package.json with web frameworks,
//! index.html, vite.config.ts, next.config.js, etc.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::fs;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

/// Configuration for web project detection
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDetectorConfig {
    /// Maximum depth to scan for project files
    pub max_scan_depth: usize,
    /// Cache TTL for detection results
    pub cache_ttl: Duration,
    /// Minimum confidence threshold to consider a project a web project
    pub confidence_threshold: f32,
    /// Custom framework patterns to detect
    pub custom_patterns: HashMap<String, Vec<String>>,
}

impl Default for WebDetectorConfig {
    fn default() -> Self {
        let mut custom_patterns = HashMap::new();
        custom_patterns.insert("react".to_string(), vec!["react".to_string(), "react-dom".to_string()]);
        custom_patterns.insert("vue".to_string(), vec!["vue".to_string(), "@vue/cli-service".to_string()]);
        custom_patterns.insert("svelte".to_string(), vec!["svelte".to_string(), "@sveltejs/kit".to_string()]);
        custom_patterns.insert("angular".to_string(), vec!["@angular/core".to_string(), "@angular/cli".to_string()]);
        custom_patterns.insert("nextjs".to_string(), vec!["next".to_string()]);
        custom_patterns.insert("nuxt".to_string(), vec!["nuxt".to_string()]);
        custom_patterns.insert("astro".to_string(), vec!["astro".to_string()]);
        custom_patterns.insert("remix".to_string(), vec!["@remix-run/react".to_string()]);
        custom_patterns.insert("vite".to_string(), vec!["vite".to_string()]);
        custom_patterns.insert("webpack".to_string(), vec!["webpack".to_string(), "webpack-cli".to_string()]);
        custom_patterns.insert("parcel".to_string(), vec!["parcel".to_string()]);
        custom_patterns.insert("esbuild".to_string(), vec!["esbuild".to_string()]);

        Self {
            max_scan_depth: 3,
            cache_ttl: Duration::from_secs(300), // 5 minutes
            confidence_threshold: 0.5,
            custom_patterns,
        }
    }
}

/// Represents a detected web project
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebProject {
    /// Unique identifier for this project
    pub id: String,
    /// Root path of the project
    pub root_path: PathBuf,
    /// Type of web framework detected
    pub framework: Option<String>,
    /// Detected package manager (npm, yarn, pnpm, bun)
    pub package_manager: Option<String>,
    /// Available npm scripts
    pub scripts: HashMap<String, String>,
    /// Development server port (if detectable from config)
    pub dev_server_port: Option<u16>,
    /// Development server URL pattern
    pub dev_server_url: Option<String>,
    /// Confidence score (0.0 - 1.0)
    pub confidence: f32,
    /// Files that were used for detection
    pub detection_files: Vec<PathBuf>,
    /// Last detection timestamp
    pub detected_at: chrono::DateTime<chrono::Utc>,
}

/// Project type classification
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectType {
    /// React application
    React,
    /// Vue application
    Vue,
    /// Svelte application
    Svelte,
    /// Angular application
    Angular,
    /// Next.js application
    NextJs,
    /// Nuxt application
    Nuxt,
    /// Astro application
    Astro,
    /// Remix application
    Remix,
    /// Vite-based application
    Vite,
    /// Webpack-based application
    Webpack,
    /// Generic HTML/CSS/JS project
    Static,
    /// Unknown project type
    Unknown,
}

impl ProjectType {
    pub fn default_dev_port(&self) -> Option<u16> {
        match self {
            ProjectType::React => Some(3000),
            ProjectType::NextJs => Some(3000),
            ProjectType::Vite => Some(5173),
            ProjectType::Vue => Some(5173),
            ProjectType::Svelte => Some(5173),
            ProjectType::Nuxt => Some(3000),
            ProjectType::Astro => Some(4321),
            ProjectType::Remix => Some(3000),
            ProjectType::Angular => Some(4200),
            ProjectType::Webpack => Some(8080),
            ProjectType::Static => Some(8080),
            ProjectType::Unknown => None,
        }
    }

    pub fn common_dev_commands(&self) -> Vec<&'static str> {
        match self {
            ProjectType::React => vec!["start", "dev"],
            ProjectType::NextJs => vec!["dev"],
            ProjectType::Vite => vec!["dev"],
            ProjectType::Vue => vec!["serve", "dev"],
            ProjectType::Svelte => vec!["dev"],
            ProjectType::Nuxt => vec!["dev"],
            ProjectType::Astro => vec!["dev"],
            ProjectType::Remix => vec!["dev"],
            ProjectType::Angular => vec!["serve", "start"],
            ProjectType::Webpack => vec!["dev", "serve"],
            ProjectType::Static => vec!["dev", "serve", "start"],
            ProjectType::Unknown => vec!["dev", "start"],
        }
    }
}

/// Result of web project detection
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectionResult {
    /// List of detected web projects
    pub projects: Vec<WebProject>,
    /// Whether detection is complete
    pub complete: bool,
    /// Any errors encountered during detection
    pub errors: Vec<String>,
    /// Time taken for detection in milliseconds
    pub duration_ms: u64,
}

/// Package.json structure for parsing
#[derive(Debug, Clone, Deserialize)]
struct PackageJson {
    name: Option<String>,
    version: Option<String>,
    scripts: Option<HashMap<String, String>>,
    dependencies: Option<HashMap<String, String>>,
    dev_dependencies: Option<HashMap<String, String>>,
    #[serde(rename = "packageManager")]
    package_manager: Option<String>,
}

/// Web project detector service
pub struct WebDetector {
    config: WebDetectorConfig,
    cache: RwLock<HashMap<PathBuf, (DetectionResult, Instant)>>,
    http_client: reqwest::Client,
}

impl WebDetector {
    /// Create a new web detector with default configuration
    pub fn new() -> Self {
        Self {
            config: WebDetectorConfig::default(),
            cache: RwLock::new(HashMap::new()),
            http_client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap_or_default(),
        }
    }

    /// Create a new web detector with custom configuration
    pub fn with_config(config: WebDetectorConfig) -> Self {
        Self {
            config,
            cache: RwLock::new(HashMap::new()),
            http_client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap_or_default(),
        }
    }

    /// Detect web projects in a workspace directory
    pub async fn detect(&self, workspace_path: &Path) -> DetectionResult {
        let start = Instant::now();

        // Check cache first
        {
            let cache = self.cache.read().await;
            if let Some((result, cached_at)) = cache.get(workspace_path) {
                if cached_at.elapsed() < self.config.cache_ttl {
                    debug!("Returning cached detection result for {}", workspace_path.display());
                    return result.clone();
                }
            }
        }

        let mut result = DetectionResult {
            projects: Vec::new(),
            complete: false,
            errors: Vec::new(),
            duration_ms: 0,
        };

        // Find all package.json files in workspace
        match self.find_package_jsons(workspace_path, 0).await {
            Ok(package_jsons) => {
                for pkg_path in package_jsons {
                    match self.analyze_package_json(&pkg_path).await {
                        Ok(Some(project)) => {
                            if project.confidence >= self.config.confidence_threshold {
                                result.projects.push(project);
                            }
                        }
                        Ok(None) => {
                            // Not a web project
                        }
                        Err(e) => {
                            result.errors.push(format!("Failed to analyze {}: {}", pkg_path.display(), e));
                        }
                    }
                }

                // Also check for static web projects (index.html without package.json)
                if result.projects.is_empty() {
                    if let Ok(static_projects) = self.detect_static_projects(workspace_path).await {
                        result.projects.extend(static_projects);
                    }
                }
            }
            Err(e) => {
                result.errors.push(format!("Failed to find package.json files: {}", e));
            }
        }

        result.complete = true;
        result.duration_ms = start.elapsed().as_millis() as u64;

        // Update cache
        {
            let mut cache = self.cache.write().await;
            cache.insert(workspace_path.to_path_buf(), (result.clone(), Instant::now()));
        }

        info!("Detected {} web projects in {} ({}ms)",
              result.projects.len(), workspace_path.display(), result.duration_ms);

        result
    }

    /// Find all package.json files in a directory tree
    async fn find_package_jsons(&self, dir: &Path, depth: usize) -> Result<Vec<PathBuf>, std::io::Error> {
        if depth > self.config.max_scan_depth {
            return Ok(Vec::new());
        }

        let mut results = Vec::new();
        let mut entries = fs::read_dir(dir).await?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();

            if path.is_dir() {
                // Skip node_modules, .git, dist, build directories
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if matches!(name, "node_modules" | ".git" | "dist" | "build" | ".next" | ".turbo" | "coverage") {
                    continue;
                }

                results.extend(self.find_package_jsons(&path, depth + 1).await?);
            } else if path.file_name().and_then(|n| n.to_str()) == Some("package.json") {
                results.push(path);
            }
        }

        Ok(results)
    }

    /// Analyze a package.json to determine if it's a web project
    async fn analyze_package_json(&self, pkg_path: &Path) -> Result<Option<WebProject>, std::io::Error> {
        let content = fs::read_to_string(pkg_path).await?;
        let pkg: PackageJson = serde_json::from_str(&content)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        let root_path = pkg_path.parent().unwrap_or(Path::new(".")).to_path_buf();

        // Collect all dependencies
        let mut all_deps = HashMap::new();
        if let Some(deps) = pkg.dependencies {
            all_deps.extend(deps);
        }
        if let Some(dev_deps) = pkg.dev_dependencies {
            all_deps.extend(dev_deps);
        }

        // Detect framework
        let mut framework_scores: HashMap<ProjectType, f32> = HashMap::new();

        for (project_type, patterns) in &self.config.custom_patterns {
            let pt = match project_type.as_str() {
                "react" => ProjectType::React,
                "vue" => ProjectType::Vue,
                "svelte" => ProjectType::Svelte,
                "angular" => ProjectType::Angular,
                "nextjs" => ProjectType::NextJs,
                "nuxt" => ProjectType::Nuxt,
                "astro" => ProjectType::Astro,
                "remix" => ProjectType::Remix,
                "vite" => ProjectType::Vite,
                "webpack" => ProjectType::Webpack,
                "parcel" => ProjectType::Webpack, // Treat as webpack-like
                "esbuild" => ProjectType::Webpack, // Treat as webpack-like
                _ => continue,
            };

            let mut score = 0.0;
            for pattern in patterns {
                if all_deps.keys().any(|k| k.contains(pattern)) {
                    score += 1.0;
                }
            }
            if score > 0.0 {
                framework_scores.insert(pt, score);
            }
        }

        // Check for config files that indicate specific frameworks
        let config_files = self.find_config_files(&root_path).await?;
        for config_file in &config_files {
            let name = config_file.file_name().and_then(|n| n.to_str()).unwrap_or("");
            match name {
                "vite.config.ts" | "vite.config.js" | "vite.config.mjs" => {
                    *framework_scores.entry(ProjectType::Vite).or_insert(0.0) += 2.0;
                }
                "next.config.js" | "next.config.mjs" | "next.config.ts" => {
                    *framework_scores.entry(ProjectType::NextJs).or_insert(0.0) += 2.0;
                }
                "nuxt.config.ts" | "nuxt.config.js" => {
                    *framework_scores.entry(ProjectType::Nuxt).or_insert(0.0) += 2.0;
                }
                "astro.config.mjs" | "astro.config.ts" => {
                    *framework_scores.entry(ProjectType::Astro).or_insert(0.0) += 2.0;
                }
                "remix.config.js" | "remix.config.ts" => {
                    *framework_scores.entry(ProjectType::Remix).or_insert(0.0) += 2.0;
                }
                "angular.json" | "angular-cli.json" => {
                    *framework_scores.entry(ProjectType::Angular).or_insert(0.0) += 2.0;
                }
                "svelte.config.js" | "svelte.config.ts" => {
                    *framework_scores.entry(ProjectType::Svelte).or_insert(0.0) += 2.0;
                }
                "webpack.config.js" | "webpack.config.ts" => {
                    *framework_scores.entry(ProjectType::Webpack).or_insert(0.0) += 1.0;
                }
                _ => {}
            }
        }

        // Determine primary framework
        let (framework, confidence) = if let Some((fw, score)) = framework_scores.iter().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()) {
            let normalized_confidence = (score / 3.0).min(1.0); // Normalize to 0-1
            (Some(fw.clone()), normalized_confidence)
        } else {
            // Check if it has any web-related dependencies
            let has_web_deps = all_deps.keys().any(|k| {
                k.contains("react") || k.contains("vue") || k.contains("svelte") ||
                k.contains("angular") || k.contains("next") || k.contains("vite") ||
                k.contains("webpack") || k.contains("rollup") || k.contains("esbuild") ||
                k.contains("parcel") || k.contains("typescript") || k.contains("@types/")
            });

            if has_web_deps {
                (Some(ProjectType::Static), 0.4)
            } else {
                (None, 0.0)
            }
        };

        // Only return a project if we have some confidence
        if confidence < self.config.confidence_threshold && framework.is_none() {
            return Ok(None);
        }

        // Detect package manager
        let package_manager = self.detect_package_manager(&root_path).await;

        // Extract scripts
        let scripts = pkg.scripts.unwrap_or_default();

        // Determine dev server port from config files
        let (dev_server_port, dev_server_url) = self.detect_dev_server_config(&root_path, framework.as_ref(), &scripts).await;

        let project = WebProject {
            id: uuid::Uuid::v7().to_string(),
            root_path,
            framework: framework.map(|f| format!("{:?}", f)),
            package_manager,
            scripts,
            dev_server_port,
            dev_server_url,
            confidence,
            detection_files: vec![pkg_path.to_path_buf()],
            detected_at: chrono::Utc::now(),
        };

        Ok(Some(project))
    }

    /// Find config files in project root
    async fn find_config_files(&self, root: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
        let mut configs = Vec::new();
        let mut entries = fs::read_dir(root).await?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.is_file() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.ends_with(".config.ts") || name.ends_with(".config.js") ||
                   name.ends_with(".config.mjs") || name == "angular.json" ||
                   name == "astro.config.mjs" || name == "astro.config.ts" {
                    configs.push(path);
                }
            }
        }

        Ok(configs)
    }

    /// Detect package manager from lock files
    async fn detect_package_manager(&self, root: &Path) -> Option<String> {
        let lock_files = [
            ("pnpm-lock.yaml", "pnpm"),
            ("yarn.lock", "yarn"),
            ("package-lock.json", "npm"),
            ("bun.lockb", "bun"),
            ("bun.lock", "bun"),
        ];

        for (lock_file, manager) in lock_files {
            if root.join(lock_file).exists() {
                return Some(manager.to_string());
            }
        }

        // Check package.json for packageManager field
        if let Ok(content) = fs::read_to_string(root.join("package.json")).await {
            if let Ok(pkg) = serde_json::from_str::<PackageJson>(&content) {
                if let Some(pm) = pkg.package_manager {
                    return Some(pm.split('@').next().unwrap_or(&pm).to_string());
                }
            }
        }

        None
    }

    /// Detect dev server configuration
    async fn detect_dev_server_config(
        &self,
        root: &Path,
        framework: Option<&ProjectType>,
        scripts: &HashMap<String, String>,
    ) -> (Option<u16>, Option<String>) {
        // First try to detect from config files
        let config_files = self.find_config_files(root).await.unwrap_or_default();

        for config_file in config_files {
            if let Ok(content) = fs::read_to_string(&config_file).await {
                // Look for port configuration
                let port_patterns = [
                    r#"port\s*:\s*(\d+)"#,
                    r#""port"\s*:\s*(\d+)"#,
                    r#"'port'\s*:\s*(\d+)"#,
                    r#"port\s*=\s*(\d+)"#,
                ];

                for pattern in &port_patterns {
                    if let Ok(re) = regex::Regex::new(pattern) {
                        if let Some(caps) = re.captures(&content) {
                            if let Some(port_str) = caps.get(1) {
                                if let Ok(port) = port_str.as_str().parse::<u16>() {
                                    return (Some(port), Some(format!("http://localhost:{}", port)));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Fall back to framework default port
        if let Some(fw) = framework {
            if let Some(port) = fw.default_dev_port() {
                return (Some(port), Some(format!("http://localhost:{}", port)));
            }
        }

        // Check scripts for port hints
        for (_, script) in scripts {
            if script.contains("--port") || script.contains("-p ") {
                let port_re = regex::Regex::new(r#"--port\s+(\d+)|-p\s+(\d+)"#).ok();
                if let Some(re) = port_re {
                    if let Some(caps) = re.captures(script) {
                        if let Some(port_str) = caps.get(1).or(caps.get(2)) {
                            if let Ok(port) = port_str.as_str().parse::<u16>() {
                                return (Some(port), Some(format!("http://localhost:{}", port)));
                            }
                        }
                    }
                }
            }
        }

        (None, None)
    }

    /// Detect static web projects (HTML files without package.json)
    async fn detect_static_projects(&self, workspace_path: &Path) -> Result<Vec<WebProject>, std::io::Error> {
        let mut projects = Vec::new();

        // Look for index.html in workspace root or subdirectories
        let mut entries = fs::read_dir(workspace_path).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.is_file() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name == "index.html" || name == "index.htm" {
                    let project = WebProject {
                        id: uuid::Uuid::v7().to_string(),
                        root_path: workspace_path.to_path_buf(),
                        framework: Some("Static".to_string()),
                        package_manager: None,
                        scripts: HashMap::new(),
                        dev_server_port: Some(8080),
                        dev_server_url: Some("http://localhost:8080".to_string()),
                        confidence: 0.6,
                        detection_files: vec![path],
                        detected_at: chrono::Utc::now(),
                    };
                    projects.push(project);
                }
            }
        }

        Ok(projects)
    }

    /// Check if a dev server is running on a given port
    pub async fn check_dev_server(&self, url: &str) -> bool {
        match self.http_client.get(url).send().await {
            Ok(response) => response.status().is_success(),
            Err(_) => false,
        }
    }

    /// Wait for dev server to become available
    pub async fn wait_for_dev_server(&self, url: &str, timeout: Duration, interval: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if self.check_dev_server(url).await {
                return true;
            }
            tokio::time::sleep(interval).await;
        }
        false
    }

    /// Get the recommended dev command for a project
    pub fn get_dev_command(&self, project: &WebProject) -> Option<String> {
        let framework = project.framework.as_deref()?;
        let pt = match framework {
            "React" => ProjectType::React,
            "Vue" => ProjectType::Vue,
            "Svelte" => ProjectType::Svelte,
            "Angular" => ProjectType::Angular,
            "NextJs" => ProjectType::NextJs,
            "Nuxt" => ProjectType::Nuxt,
            "Astro" => ProjectType::Astro,
            "Remix" => ProjectType::Remix,
            "Vite" => ProjectType::Vite,
            "Webpack" => ProjectType::Webpack,
            "Static" => ProjectType::Static,
            _ => ProjectType::Unknown,
        };

        let pm = project.package_manager.as_deref().unwrap_or("npm");

        for cmd in pt.common_dev_commands() {
            if project.scripts.contains_key(cmd) {
                return Some(format!("{} run {}", pm, cmd));
            }
        }

        None
    }

    /// Clear the detection cache
    pub async fn clear_cache(&self) {
        self.cache.write().await.clear();
    }

    /// Invalidate cache for a specific workspace
    pub async fn invalidate_cache(&self, workspace_path: &Path) {
        self.cache.write().await.remove(workspace_path);
    }

    /// List all detected projects from cache (for a workspace)
    pub async fn list_projects(&self, workspace_path: &Path) -> Vec<WebProject> {
        let cache = self.cache.read().await;
        if let Some((result, _)) = cache.get(workspace_path) {
            return result.projects.clone();
        }
        Vec::new()
    }

    /// Get a specific project by ID
    pub async fn get_project(&self, project_id: &str) -> Option<WebProject> {
        let cache = self.cache.read().await;
        for (_, (result, _)) in cache.iter() {
            for project in &result.projects {
                if project.id == project_id {
                    return Some(project.clone());
                }
            }
        }
        None
    }
}

impl Default for WebDetector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use tokio::fs;

    #[tokio::test]
    async fn test_detect_react_project() {
        let temp_dir = TempDir::new().unwrap();
        let pkg_json = r#"{
            "name": "test-react-app",
            "version": "1.0.0",
            "dependencies": {
                "react": "^18.0.0",
                "react-dom": "^18.0.0"
            },
            "scripts": {
                "start": "react-scripts start",
                "build": "react-scripts build"
            }
        }"#;

        fs::write(temp_dir.path().join("package.json"), pkg_json).await.unwrap();

        let detector = WebDetector::new();
        let result = detector.detect(temp_dir.path()).await;

        assert!(!result.projects.is_empty());
        let project = &result.projects[0];
        assert_eq!(project.framework, Some("React".to_string()));
        assert!(project.confidence > 0.5);
    }

    #[tokio::test]
    async fn test_detect_vite_project() {
        let temp_dir = TempDir::new().unwrap();
        let pkg_json = r#"{
            "name": "test-vite-app",
            "version": "1.0.0",
            "devDependencies": {
                "vite": "^5.0.0"
            },
            "scripts": {
                "dev": "vite",
                "build": "vite build"
            }
        }"#;

        fs::write(temp_dir.path().join("package.json"), pkg_json).await.unwrap();
        fs::write(temp_dir.path().join("vite.config.ts"), "export default {}").await.unwrap();

        let detector = WebDetector::new();
        let result = detector.detect(temp_dir.path()).await;

        assert!(!result.projects.is_empty());
        let project = &result.projects[0];
        assert_eq!(project.framework, Some("Vite".to_string()));
        assert_eq!(project.dev_server_port, Some(5173));
    }

    #[tokio::test]
    async fn test_detect_nextjs_project() {
        let temp_dir = TempDir::new().unwrap();
        let pkg_json = r#"{
            "name": "test-nextjs-app",
            "version": "1.0.0",
            "dependencies": {
                "next": "^14.0.0",
                "react": "^18.0.0",
                "react-dom": "^18.0.0"
            },
            "scripts": {
                "dev": "next dev",
                "build": "next build"
            }
        }"#;

        fs::write(temp_dir.path().join("package.json"), pkg_json).await.unwrap();
        fs::write(temp_dir.path().join("next.config.js"), "module.exports = {}").await.unwrap();

        let detector = WebDetector::new();
        let result = detector.detect(temp_dir.path()).await;

        assert!(!result.projects.is_empty());
        let project = &result.projects[0];
        assert_eq!(project.framework, Some("NextJs".to_string()));
        assert_eq!(project.dev_server_port, Some(3000));
    }

    #[tokio::test]
    async fn test_static_project_detection() {
        let temp_dir = TempDir::new().unwrap();
        fs::write(temp_dir.path().join("index.html"), "<html><body>Hello</body></html>").await.unwrap();

        let detector = WebDetector::new();
        let result = detector.detect(temp_dir.path()).await;

        assert!(!result.projects.is_empty());
        let project = &result.projects[0];
        assert_eq!(project.framework, Some("Static".to_string()));
    }
}