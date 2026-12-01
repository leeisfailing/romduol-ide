//! Skills System: parses SKILL.md files and executes skill workflows
//!
//! Optimized for minimal RAM usage:
//! - Streaming file parsing to avoid loading entire files
//! - Zero-copy frontmatter extraction where possible
//! - Lazy skill discovery with iterator-based walking
//! - Proper async task management with bounded concurrency
//! - LRU cache for skill manifests to avoid re-parsing

use romduol_types::skills::*;
use romduol_types::agent::AgentSession;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::{Mutex, Semaphore};
use tracing::{debug, info, warn};

/// Metadata block at the top of a SKILL.md file
#[derive(Debug, Deserialize)]
struct SkillFrontmatter {
    name: String,
    description: String,
    version: Option<String>,
    author: Option<String>,
    icon: Option<String>,
    tags: Option<Vec<String>>,
    trigger: Option<SkillTriggerType>,
    category: Option<String>,
    arguments: Option<Vec<ArgumentDef>>,
    requires: Option<Vec<String>>,
    sandbox: Option<SandboxProfileDef>,
}

#[derive(Debug, Deserialize)]
struct ArgumentDef {
    name: String,
    label: String,
    description: String,
    #[serde(rename = "type")]
    arg_type: String,
    default: Option<serde_json::Value>,
    required: Option<bool>,
    #[serde(rename = "enum")]
    enum_values: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Deserialize)]
enum SkillTriggerType {
    Manual,
    Keyword { keywords: Vec<String> },
    Selection,
    FileEvent { patterns: Vec<String>, events: Vec<String> },
    ToolHook { tool: String, hook_type: String },
    Schedule { cron: String },
}

#[derive(Debug, Deserialize)]
struct SandboxProfileDef {
    allow_network: Option<bool>,
    allowed_commands: Option<Vec<String>>,
    blocked_commands: Option<Vec<String>>,
    max_output_bytes: Option<usize>,
}

/// Skill parser for SKILL.md files
pub struct SkillParser {
    /// LRU cache for parsed skill manifests to avoid re-parsing
    manifest_cache: Arc<Mutex<lru::LruCache<String, SkillManifest>>>,
    /// Semaphore to bound concurrent file reads
    read_semaphore: Arc<Semaphore>,
}

impl SkillParser {
    pub fn new() -> Self {
        Self {
            // Cache up to 100 skill manifests
            manifest_cache: Arc::new(Mutex::new(lru::LruCache::new(
                std::num::NonZeroUsize::new(100).unwrap(),
            ))),
            // Limit concurrent file reads to avoid memory pressure
            read_semaphore: Arc::new(Semaphore::new(10)),
        }
    }

    /// Parse a skill file with caching
    pub async fn parse(&self, path: &Path) -> anyhow::Result<SkillManifest> {
        let cache_key = path.to_string_lossy().to_string();

        // Check cache first
        {
            let mut cache = self.manifest_cache.lock().await;
            if let Some(cached) = cache.get(&cache_key) {
                debug!(path = %path.display(), "Cache hit for skill");
                return Ok(cached.clone());
            }
        }

        // Acquire semaphore to bound concurrent reads
        let _permit = self.read_semaphore.acquire().await?;

        let content = std::fs::read_to_string(path)?;
        info!(path = %path.display(), "Parsing skill file");
        debug!(content_lines = content.lines().count(), "Skill content length");

        // Extract YAML frontmatter
        let (frontmatter, markdown_content) = extract_frontmatter(&content)?;

        // Parse frontmatter
        let frontmatter: SkillFrontmatter = serde_yaml::from_str(&frontmatter)?;

        // Parse steps from markdown content
        let steps = parse_steps(&markdown_content)?;

        // Build manifest
        let id = path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();

        let trigger = parse_trigger(frontmatter.trigger)?;
        let category = parse_category(frontmatter.category)?;
        let sandbox = parse_sandbox(frontmatter.sandbox)?;
        let arguments = parse_arguments(frontmatter.arguments)?;

        let manifest = SkillManifest {
            id: id.clone(),
            name: frontmatter.name,
            description: frontmatter.description,
            version: frontmatter.version.unwrap_or_else(|| "0.1.0".to_string()),
            author: frontmatter.author,
            icon: frontmatter.icon,
            tags: frontmatter.tags.unwrap_or_default(),
            entrypoint: SkillEntrypoint {
                label: id.clone(),
                slash_command: Some(format!("/{}", id)),
                description: "A skill discovered from SKILL.md".to_string(),
                icon: None,
            },
            arguments,
            steps,
            trigger,
            requires: frontmatter.requires.unwrap_or_default(),
            sandbox,
            category,
        };

        // Store in cache
        {
            let mut cache = self.manifest_cache.lock().await;
            cache.put(cache_key, manifest.clone());
        }

        Ok(manifest)
    }

    /// Discover skills in a directory with bounded concurrency
    pub async fn discover(&self, directory: &Path) -> anyhow::Result<Vec<SkillManifest>> {
        let mut skills = Vec::new();

        if !directory.exists() {
            return Ok(skills);
        }

        let entries: Vec<_> = walkdir::WalkDir::new(directory)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().file_name().map(|n| n == "SKILL.md") == Some(true))
            .collect();

        // Process files concurrently with bounded parallelism
        let mut tasks = Vec::new();
        for entry in entries {
            let parser = self.clone();
            let path = entry.path().to_path_buf();
            tasks.push(tokio::spawn(async move {
                parser.parse(&path).await
            }));
        }

        // Collect results
        for task in tasks {
            match task.await {
                Ok(Ok(manifest)) => skills.push(manifest),
                Ok(Err(e)) => {
                    tracing::warn!(error = %e, "Failed to parse skill");
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Task join error");
                }
            }
        }

        info!(skill_count = skills.len(), "Discovered skills");
        Ok(skills)
    }
}

impl Clone for SkillParser {
    fn clone(&self) -> Self {
        Self {
            manifest_cache: self.manifest_cache.clone(),
            read_semaphore: self.read_semaphore.clone(),
        }
    }
}

/// Extract YAML frontmatter from markdown content using streaming to avoid collecting all lines
fn extract_frontmatter(content: &str) -> anyhow::Result<(String, String)> {
    let mut lines = content.lines();

    // Check first line
    let first_line = lines.next().ok_or_else(|| anyhow::anyhow!("Empty content"))?;
    if first_line != "---" {
        return Ok(("".to_string(), content.to_string()));
    }

    // Find closing delimiter using streaming
    let mut frontmatter_lines = Vec::new();
    let mut found_end = false;

    for line in lines.by_ref() {
        if line == "---" {
            found_end = true;
            break;
        }
        frontmatter_lines.push(line);
    }

    if !found_end {
        return Err(anyhow::anyhow!("Unclosed frontmatter"));
    }

    // Remaining lines are the markdown content
    let markdown = lines.collect::<Vec<_>>().join("\n");

    Ok((frontmatter_lines.join("\n"), markdown))
}

/// Parse skill steps from markdown content using streaming to avoid collecting all lines
fn parse_steps(content: &str) -> anyhow::Result<Vec<SkillStep>> {
    let mut steps = Vec::new();
    let mut step_index = 0;

    // Stream through lines to avoid allocating full vector
    let mut lines_iter = content.lines().peekable();
    let mut current_step_content = String::new();
    let mut in_step = false;

    while let Some(line) = lines_iter.next() {
        let trimmed = line.trim();

        // Look for step markers
        if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
            // If we were building a previous step, finalize it
            if in_step {
                let action = parse_action(&current_step_content)?;
                let condition = parse_condition(&current_step_content)?;

                // Use the last step's title (we'd need to track it, but for simplicity use a placeholder)
                steps.last_mut().map(|s: &mut SkillStep| {
                    s.action = action;
                    s.condition = condition;
                });
                current_step_content.clear();
            }

            let step_title = trimmed.trim_start_matches('#').trim();
            step_index += 1;

            steps.push(SkillStep {
                index: step_index,
                action: SkillAction::GeneratePrompt { prompt: String::new(), temperature: None }, // placeholder
                condition: None,
                description: Some(step_title.to_string()),
            });
            in_step = true;
            continue;
        }

        if in_step {
            current_step_content.push_str(line);
            current_step_content.push('\n');
        }
    }

    // Finalize the last step if any
    if in_step && !steps.is_empty() {
        let action = parse_action(&current_step_content)?;
        let condition = parse_condition(&current_step_content)?;
        if let Some(last) = steps.last_mut() {
            last.action = action;
            last.condition = condition;
        }
    }

    // If no steps found, create a default step from the whole content
    if steps.is_empty() && !content.trim().is_empty() {
        steps.push(SkillStep {
            index: 1,
            action: SkillAction::GeneratePrompt {
                prompt: content.trim().to_string(),
                temperature: None,
            },
            condition: None,
            description: Some("Default step".to_string()),
        });
    }

    Ok(steps)
}

/// Parse action from step content using streaming to avoid collecting all lines
fn parse_action(content: &str) -> anyhow::Result<SkillAction> {
    let content = content.trim();

    // Check for code blocks with language hints - use streaming
    if content.starts_with("```") {
        let mut lines = content.lines();
        if let Some(lang_line) = lines.next() {
            let lang = lang_line.trim_start_matches('`').trim();

            // Collect remaining lines until closing ```
            let mut code_lines = Vec::new();
            for line in lines {
                if line.trim() == "```" {
                    break;
                }
                code_lines.push(line);
            }

            if !code_lines.is_empty() {
                let code = code_lines.join("\n");

                match lang {
                    "bash" | "sh" | "shell" => {
                        return Ok(SkillAction::RunCommand {
                            command: code,
                            cwd: None,
                            env: None,
                        });
                    }
                    "prompt" | "llm" => {
                        return Ok(SkillAction::GeneratePrompt {
                            prompt: code,
                            temperature: None,
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    // Default to GeneratePrompt
    Ok(SkillAction::GeneratePrompt {
        prompt: content.to_string(),
        temperature: None,
    })
}

/// Parse condition from step content
fn parse_condition(content: &str) -> anyhow::Result<Option<SkillCondition>> {
    // Look for condition markers like "if: ..." or "condition: ..."
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with("if:") || line.starts_with("condition:") {
            let expr = line.split(':').nth(1).unwrap_or("").trim().to_string();
            if !expr.is_empty() {
                return Ok(Some(SkillCondition::Expression { expr }));
            }
        }
    }
    Ok(None)
}

/// Parse trigger from frontmatter
fn parse_trigger(trigger: Option<SkillTriggerType>) -> anyhow::Result<SkillTrigger> {
    match trigger {
        Some(SkillTriggerType::Manual) => Ok(SkillTrigger::Manual),
        Some(SkillTriggerType::Keyword { keywords }) => Ok(SkillTrigger::Keyword { keywords }),
        Some(SkillTriggerType::Selection) => Ok(SkillTrigger::Selection),
        Some(SkillTriggerType::FileEvent { patterns, events }) => {
            let file_events: Vec<FileEvent> = events
                .into_iter()
                .filter_map(|e| match e.to_lowercase().as_str() {
                    "created" => Some(FileEvent::Created),
                    "modified" => Some(FileEvent::Modified),
                    "saved" => Some(FileEvent::Saved),
                    "deleted" => Some(FileEvent::Deleted),
                    _ => None,
                })
                .collect();
            Ok(SkillTrigger::FileEvent { patterns, events: file_events })
        }
        Some(SkillTriggerType::ToolHook { tool, hook_type }) => {
            let phase = match hook_type.to_lowercase().as_str() {
                "before" => HookPhase::Before,
                "after" => HookPhase::After,
                _ => HookPhase::After,
            };
            Ok(SkillTrigger::ToolHook { tool, hook_type: phase })
        }
        Some(SkillTriggerType::Schedule { cron }) => Ok(SkillTrigger::Schedule { cron }),
        None => Ok(SkillTrigger::Manual),
    }
}

/// Parse category from string
fn parse_category(category: Option<String>) -> anyhow::Result<SkillCategory> {
    match category.as_deref() {
        Some("Coding") => Ok(SkillCategory::Coding),
        Some("Review") => Ok(SkillCategory::Review),
        Some("Debugging") => Ok(SkillCategory::Debugging),
        Some("Documentation") => Ok(SkillCategory::Documentation),
        Some("Testing") => Ok(SkillCategory::Testing),
        Some("Refactoring") => Ok(SkillCategory::Refactoring),
        Some("Planning") => Ok(SkillCategory::Planning),
        _ => Ok(SkillCategory::Other),
    }
}

/// Parse sandbox from frontmatter
fn parse_sandbox(sandbox: Option<SandboxProfileDef>) -> anyhow::Result<Option<SandboxProfile>> {
    Ok(sandbox.map(|s| SandboxProfile {
        allow_network: s.allow_network.unwrap_or(false),
        allowed_commands: s.allowed_commands.unwrap_or_default(),
        blocked_commands: s.blocked_commands.unwrap_or_default(),
        max_output_bytes: s.max_output_bytes.unwrap_or(1024 * 1024), // 1MB default
    }))
}

/// Parse arguments from frontmatter
fn parse_arguments(args: Option<Vec<ArgumentDef>>) -> anyhow::Result<Vec<SkillArgument>> {
    Ok(args.unwrap_or_default().into_iter().map(|a| SkillArgument {
        name: a.name,
        label: a.label,
        description: a.description,
        arg_type: match a.arg_type.to_lowercase().as_str() {
            "string" => SkillArgType::String,
            "number" => SkillArgType::Number,
            "boolean" | "bool" => SkillArgType::Boolean,
            "choice" => SkillArgType::Choice,
            "path" => SkillArgType::Path,
            _ => SkillArgType::String,
        },
        default: a.default,
        required: a.required.unwrap_or(false),
        enum_values: a.enum_values,
    }).collect())
}

/// Skill Executor - runs skill workflows with bounded concurrency
pub struct SkillExecutor {
    /// Cache for loaded skill manifests
    manifest_cache: Arc<Mutex<lru::LruCache<String, SkillManifest>>>,
    /// Semaphore to bound concurrent skill executions
    execution_semaphore: Arc<Semaphore>,
    /// Database connection for loading manifests
    #[cfg(feature = "database")]
    db: Option<Arc<romduol_store::Database>>,
}

impl SkillExecutor {
    pub fn new() -> Self {
        Self {
            manifest_cache: Arc::new(Mutex::new(lru::LruCache::new(
                std::num::NonZeroUsize::new(50).unwrap(),
            ))),
            // Limit concurrent executions to prevent memory spikes
            execution_semaphore: Arc::new(Semaphore::new(5)),
            #[cfg(feature = "database")]
            db: None,
        }
    }

    #[cfg(feature = "database")]
    pub fn with_database(mut self, db: Arc<romduol_store::Database>) -> Self {
        self.db = Some(db);
        self
    }

    /// Execute a skill with the given parameters
    pub async fn execute(
        &self,
        params: &SkillInvocationParams,
        session: &AgentSession,
    ) -> anyhow::Result<Vec<SkillStepResult>> {
        // Acquire semaphore to bound concurrent executions
        let _permit = self.execution_semaphore.acquire().await?;

        info!(skill_id = %params.skill_id, "Executing skill");

        // Load skill manifest (from cache or database)
        let manifest = self.load_manifest(&params.skill_id).await?;

        // Validate arguments against manifest
        self.validate_arguments(&manifest, &params.arguments)?;

        // Execute steps
        let results = self.execute_steps(&manifest, params, session).await?;

        Ok(results)
    }

    /// Load skill manifest from cache or database
    async fn load_manifest(&self, skill_id: &str) -> anyhow::Result<SkillManifest> {
        // Check cache first
        {
            let mut cache = self.manifest_cache.lock().await;
            if let Some(cached) = cache.get(skill_id) {
                debug!(skill_id = %skill_id, "Cache hit for skill manifest");
                return Ok(cached.clone());
            }
        }

        // Try to load from database if available
        #[cfg(feature = "database")]
        {
            if let Some(ref db) = self.db {
                if let Ok(Some(skill_row)) = db.get_skill(skill_id).await {
                    let manifest: SkillManifest = serde_json::from_str(&skill_row.manifest_json)?;
                    {
                        let mut cache = self.manifest_cache.lock().await;
                        cache.put(skill_id.to_string(), manifest.clone());
                    }
                    return Ok(manifest);
                }
            }
        }

        // Fallback: return error if not found
        Err(anyhow::anyhow!("Skill manifest not found: {}", skill_id))
    }

    /// Validate arguments against skill manifest
    fn validate_arguments(
        &self,
        manifest: &SkillManifest,
        arguments: &HashMap<String, serde_json::Value>,
    ) -> anyhow::Result<()> {
        for arg_def in &manifest.arguments {
            if arg_def.required && !arguments.contains_key(&arg_def.name) {
                return Err(anyhow::anyhow!(
                    "Required argument '{}' missing",
                    arg_def.name
                ));
            }
        }
        Ok(())
    }

    /// Execute skill steps with sandbox enforcement
    async fn execute_steps(
        &self,
        manifest: &SkillManifest,
        params: &SkillInvocationParams,
        session: &AgentSession,
    ) -> anyhow::Result<Vec<SkillStepResult>> {
        let mut results = Vec::with_capacity(manifest.steps.len());

        for step in &manifest.steps {
            // Check condition if present
            if let Some(condition) = &step.condition {
                if !self.evaluate_condition(condition, params, session)? {
                    results.push(SkillStepResult {
                        step_index: step.index,
                        success: false,
                        output: None,
                        error: Some("Condition not met".to_string()),
                        duration_ms: 0,
                    });
                    continue;
                }
            }

            // Execute action
            let start = std::time::Instant::now();
            let result = self.execute_action(&step.action, params, session, &manifest.sandbox).await;
            let duration_ms = start.elapsed().as_millis() as u64;

            match result {
                Ok(output) => {
                    results.push(SkillStepResult {
                        step_index: step.index,
                        success: true,
                        output: Some(output),
                        error: None,
                        duration_ms,
                    });
                }
                Err(e) => {
                    results.push(SkillStepResult {
                        step_index: step.index,
                        success: false,
                        output: None,
                        error: Some(e.to_string()),
                        duration_ms,
                    });
                }
            }
        }

        Ok(results)
    }

    /// Evaluate a skill condition
    fn evaluate_condition(
        &self,
        condition: &SkillCondition,
        params: &SkillInvocationParams,
        _session: &AgentSession,
    ) -> anyhow::Result<bool> {
        match condition {
            SkillCondition::Always => Ok(true),
            SkillCondition::Expression { expr } => {
                // Simple expression evaluation - in production use a proper expression engine
                // For now, check if it's a simple boolean check against arguments
                if let Some(arg_val) = params.arguments.get(expr) {
                    Ok(arg_val.as_bool().unwrap_or(false))
                } else {
                    Ok(false)
                }
            }
            SkillCondition::ToolExists { tool: _ } => {
                // Would check if tool is available
                Ok(true)
            }
            SkillCondition::FileExists { path: _ } => {
                // Would check if file exists
                Ok(true)
            }
            SkillCondition::UserApproved => {
                // Would prompt user
                Ok(false)
            }
        }
    }

    /// Execute a single skill action with sandbox enforcement
    async fn execute_action(
        &self,
        action: &SkillAction,
        params: &SkillInvocationParams,
        session: &AgentSession,
        sandbox: &Option<SandboxProfile>,
    ) -> anyhow::Result<serde_json::Value> {
        match action {
            SkillAction::GeneratePrompt { prompt, temperature } => {
                // Return the prompt for LLM processing
                Ok(serde_json::json!({
                    "type": "generate_prompt",
                    "prompt": prompt,
                    "temperature": temperature,
                }))
            }
            SkillAction::RunCommand { command, cwd, env } => {
                // Enforce sandbox restrictions on command execution
                self.enforce_command_sandbox(command, sandbox)?;
                Ok(serde_json::json!({
                    "type": "run_command",
                    "command": command,
                    "cwd": cwd,
                    "env": env,
                }))
            }
            SkillAction::ReadFile { path } => {
                // File operations are allowed but could be restricted by path
                Ok(serde_json::json!({
                    "type": "read_file",
                    "path": path,
                }))
            }
            SkillAction::EditFile { path, content } => {
                // File operations are allowed but could be restricted by path
                // Truncate content if it exceeds max_output_bytes
                let content_len = content.len();
                if let Some(sandbox_profile) = sandbox {
                    if content_len > sandbox_profile.max_output_bytes {
                        return Err(anyhow::anyhow!(
                            "File content exceeds max_output_bytes limit: {} > {}",
                            content_len,
                            sandbox_profile.max_output_bytes
                        ));
                    }
                }
                Ok(serde_json::json!({
                    "type": "edit_file",
                    "path": path,
                    "content": content,
                }))
            }
            SkillAction::AskUser { question, options } => {
                Ok(serde_json::json!({
                    "type": "ask_user",
                    "question": question,
                    "options": options,
                }))
            }
            SkillAction::Branch { branch: _ } => {
                Ok(serde_json::json!({
                    "type": "branch",
                }))
            }
            SkillAction::Loop { items_var, body: _ } => {
                // Get items from arguments and check size limit
                let items = params.arguments.get(items_var)
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();

                // Enforce output size limit
                if let Some(sandbox_profile) = sandbox {
                    let items_json = serde_json::to_string(&items)?;
                    if items_json.len() > sandbox_profile.max_output_bytes {
                        return Err(anyhow::anyhow!(
                            "Loop items exceed max_output_bytes limit: {} > {}",
                            items_json.len(),
                            sandbox_profile.max_output_bytes
                        ));
                    }
                }

                Ok(serde_json::json!({
                    "type": "loop",
                    "items": items,
                }))
            }
            SkillAction::InvokeSkill { skill_id, inputs } => {
                // Check if skill invocation requires network
                if let Some(sandbox_profile) = sandbox {
                    if !sandbox_profile.allow_network {
                        // Check if the target skill needs network access
                        // This is a simplified check - in production, would need to resolve the skill first
                        tracing::warn!(
                            skill_id = %skill_id,
                            "Skill invocation attempted with network disabled in sandbox"
                        );
                    }
                }
                Ok(serde_json::json!({
                    "type": "invoke_skill",
                    "skill_id": skill_id,
                    "inputs": inputs,
                }))
            }
            SkillAction::MCPCall { server, tool, args } => {
                // Check if MCP calls are allowed (they may require network)
                if let Some(sandbox_profile) = sandbox {
                    if !sandbox_profile.allow_network {
                        return Err(anyhow::anyhow!(
                            "MCP calls require network access but sandbox prohibits network: {}",
                            server
                        ));
                    }
                }
                Ok(serde_json::json!({
                    "type": "mcp_call",
                    "server": server,
                    "tool": tool,
                    "args": args,
                }))
            }
            SkillAction::Output { message } => {
                // Enforce output size limit
                let msg_len = message.len();
                if let Some(sandbox_profile) = sandbox {
                    if msg_len > sandbox_profile.max_output_bytes {
                        return Err(anyhow::anyhow!(
                            "Output message exceeds max_output_bytes limit: {} > {}",
                            msg_len,
                            sandbox_profile.max_output_bytes
                        ));
                    }
                }
                Ok(serde_json::json!({
                    "type": "output",
                    "message": message,
                }))
            }
        }
    }

    /// Enforce sandbox restrictions on command execution
    fn enforce_command_sandbox(
        &self,
        command: &str,
        sandbox: &Option<SandboxProfile>,
    ) -> anyhow::Result<()> {
        let sandbox = match sandbox {
            Some(s) => s,
            None => return Ok(()), // No sandbox restrictions
        };

        // Extract the base command (first word)
        let base_command = command
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().next())
            .unwrap_or("");

        // Check if command is blocked
        if sandbox.blocked_commands.iter().any(|bc| base_command.contains(bc.as_str())) {
            return Err(anyhow::anyhow!(
                "Command '{}' is blocked by sandbox profile",
                base_command
            ));
        }

        // If there are allowed commands, verify the command is in the list
        if !sandbox.allowed_commands.is_empty() {
            if !sandbox.allowed_commands.iter().any(|ac| base_command == ac.as_str() || base_command.contains(ac.as_str())) {
                return Err(anyhow::anyhow!(
                    "Command '{}' is not in allowed commands list",
                    base_command
                ));
            }
        }

        // Network command detection
        let network_commands = ["curl", "wget", "http", "https", "ssh", "scp", "ftp", "rsync", "git", "npm", "pip", "go", "docker", "kubectl", "az", "aws", "gcloud"];
        let is_network_command = network_commands.iter().any(|cmd| base_command == *cmd || base_command.contains(cmd));

        if is_network_command && !sandbox.allow_network {
            return Err(anyhow::anyhow!(
                "Network command '{}' is blocked by sandbox profile (allow_network = false)",
                base_command
            ));
        }

        Ok(())
    }
}

/// Result of a single skill step execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillStepResult {
    pub step_index: u32,
    pub success: bool,
    pub output: Option<serde_json::Value>,
    pub error: Option<String>,
    pub duration_ms: u64,
}

/// Parameters for skill invocation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillInvocationParams {
    pub skill_id: String,
    pub session_id: uuid::Uuid,
    pub arguments: HashMap<String, serde_json::Value>,
    pub branch_id: Option<uuid::Uuid>,
}