//! Agent Skills system types

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc};

/// Skill trigger event type
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillTrigger {
    /// Always ready (skill menu only)
    Manual,
    /// Triggered when user types a pattern
    Keyword { keywords: Vec<String> },
    /// Triggered on certain file events
    FileEvent { patterns: Vec<String>, events: Vec<FileEvent> },
    /// Triggered on context selection (selected text)
    Selection,
    /// Triggered before/after tool execution
    ToolHook { tool: String, hook_type: HookPhase },
    /// Periodic schedule (cron-like)
    Schedule { cron: String },
}

/// File event type for triggers
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileEvent {
    Created,
    Modified,
    Saved,
    Deleted,
}

/// Phase of tool hook
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookPhase {
    Before,
    After,
}

/// A single step in a skill
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillStep {
    pub index: u32,
    pub action: SkillAction,
    pub condition: Option<SkillCondition>,
    pub description: Option<String>,
}

/// Action a skill step performs
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "PascalCase")]
pub enum SkillAction {
    /// Generate a prompt to LLM
    GeneratePrompt { prompt: String, temperature: Option<f32> },
    /// Execute a shell command
    RunCommand { command: String, cwd: Option<String>, env: Option<HashMap<String, String>> },
    /// Read a file
    ReadFile { path: String },
    /// Write or edit a file
    EditFile { path: String, content: String },
    /// Ask the user for confirmation
    AskUser { question: String, options: Vec<String> },
    /// Conditional branching
    Branch { branch: String },
    /// Loop over a list
    Loop { items_var: String, body: Vec<SkillStep> },
    /// Call another skill
    InvokeSkill { skill_id: String, inputs: HashMap<String, String> },
    /// Use an MCP tool
    MCPCall { server: String, tool: String, args: HashMap<String, serde_json::Value> },
    /// Output message to conversation
    Output { message: String },
}

/// Condition for a skill step
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "PascalCase")]
pub enum SkillCondition {
    Always,
    Expression { expr: String },
    ToolExists { tool: String },
    FileExists { path: String },
    UserApproved,
}

/// Entrypoint declaration for a skill
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillEntrypoint {
    pub label: String,
    pub slash_command: Option<String>, // e.g. "/review"
    pub description: String,
    pub icon: Option<String>, // emoji or icon class
}

/// Argument definition for a skill invocation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillArgument {
    pub name: String,
    pub label: String,
    pub description: String,
    #[serde(rename = "type")]
    pub arg_type: SkillArgType,
    pub default: Option<serde_json::Value>,
    pub required: bool,
    pub enum_values: Option<Vec<serde_json::Value>>,
}

/// Argument type
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillArgType {
    String,
    Number,
    Boolean,
    Choice,
    Path,
}

/// Complete skill manifest (parsed from SKILL.md)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillManifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: Option<String>,
    pub icon: Option<String>,
    pub tags: Vec<String>,
    pub entrypoint: SkillEntrypoint,
    pub arguments: Vec<SkillArgument>,
    pub steps: Vec<SkillStep>,
    pub trigger: SkillTrigger,
    pub requires: Vec<String>, // IDs of other skills or tools it depends on
    pub sandbox: Option<SandboxProfile>,
    pub category: SkillCategory,
}

/// Skill category
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum SkillCategory {
    Coding,
    Review,
    Debugging,
    Documentation,
    Testing,
    Refactoring,
    Planning,
    Other,
}

/// Simple reference used in sessions without full details
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRef {
    pub id: String,
    pub name: String,
    pub version: String,
    pub category: SkillCategory,
    pub active: bool,
}

/// Runtime state of a skill execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillInvocation {
    pub id: Uuid,
    pub skill_id: String,
    pub skill_version: String,
    pub arguments: HashMap<String, serde_json::Value>,
    pub current_step: u32,
    pub status: SkillInvocationStatus,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Invocation status
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum SkillInvocationStatus {
    Pending,
    Running,
    WaitingForInput,
    Completed,
    Failed,
    Cancelled,
}

/// Sandbox profile for skill execution (subset of MCP sandbox)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxProfile {
    pub allow_network: bool,
    pub allowed_commands: Vec<String>,
    pub blocked_commands: Vec<String>,
    pub max_output_bytes: usize,
}

/// Parameters for skill invocation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillInvocationParams {
    pub skill_id: String,
    pub session_id: Uuid,
    pub arguments: HashMap<String, serde_json::Value>,
    pub branch_id: Option<Uuid>,
}