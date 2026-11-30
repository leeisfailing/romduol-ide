//! Tool Executor: runs LLM-recommended tools with sandboxing
//!
//! Optimized for minimal RAM usage:
//! - Uses Arc<RwLock<HashMap>> for O(1) tool lookup instead of O(n) iteration
//! - Shares tool instances via Arc to avoid cloning
//! - Reuses romduol_types::agent::ToolResult to avoid duplicate enum
//! - Supports optional concurrency limiting via semaphore

use async_trait::async_trait;
use romduol_types::agent::{ToolCall, ToolResult as TypesToolResult};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{RwLock, Semaphore};
use tracing::debug;

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn input_schema(&self) -> Value;
    async fn execute(&self, args: &Value) -> TypesToolResult;
}

/// Configuration for tool executor behavior
#[derive(Debug, Clone)]
pub struct ToolExecutorConfig {
    /// Maximum concurrent tool executions (None = unlimited)
    pub max_concurrent: Option<usize>,
}

impl Default for ToolExecutorConfig {
    fn default() -> Self {
        Self { max_concurrent: None }
    }
}

pub struct ToolExecutor {
    tools: Arc<RwLock<HashMap<String, Arc<dyn Tool>>>>,
    semaphore: Option<Arc<Semaphore>>,
}

impl ToolExecutor {
    /// Create a new ToolExecutor with default config
    pub fn new() -> Self {
        Self::with_config(ToolExecutorConfig::default())
    }

    /// Create a new ToolExecutor with custom config
    pub fn with_config(config: ToolExecutorConfig) -> Self {
        let semaphore = config.max_concurrent.map(|n| Arc::new(Semaphore::new(n)));
        Self {
            tools: Arc::new(RwLock::new(HashMap::new())),
            semaphore,
        }
    }

    /// Register a tool with the executor
    /// Returns the previous tool if one existed with the same name
    pub async fn register<T: Tool + 'static>(&self, tool: T) -> Option<Arc<dyn Tool>> {
        let mut tools = self.tools.write().await;
        tools.insert(tool.name().to_string(), Arc::new(tool))
    }

    /// Execute a tool call
    /// Uses semaphore for optional concurrency limiting
    pub async fn execute_call(&self, call: &ToolCall) -> TypesToolResult {
        debug!(tool_name = call.name, "Executing tool");

        // Acquire semaphore permit if configured
        let _permit = if let Some(sem) = &self.semaphore {
            Some(sem.acquire().await.ok())
        } else {
            None
        };

        let tools = self.tools.read().await;
        if let Some(tool) = tools.get(&call.name) {
            tool.execute(&call.arguments).await
        } else {
            TypesToolResult::Error {
                call_id: call.id.clone(),
                success: false,
                output: Value::Null,
                error: Some(format!("Unknown tool: {}", call.name)),
            }
        }
    }

    /// Get a list of all registered tool names (minimal allocation)
    pub async fn tool_names(&self) -> Vec<String> {
        let tools = self.tools.read().await;
        tools.keys().cloned().collect()
    }

    /// Get a tool by name (lock-free read for execution)
    pub async fn get_tool(&self, name: &str) -> Option<Arc<dyn Tool>> {
        let tools = self.tools.read().await;
        tools.get(name).cloned()
    }

    /// List all tools as trait objects (for schema generation)
    /// Note: This allocates a new Vec, prefer tool_names() when possible
    pub async fn list_tools(&self) -> Vec<Arc<dyn Tool>> {
        let tools = self.tools.read().await;
        tools.values().cloned().collect()
    }

    /// Number of registered tools
    pub async fn len(&self) -> usize {
        self.tools.read().await.len()
    }

    /// Check if no tools are registered
    pub async fn is_empty(&self) -> bool {
        self.tools.read().await.is_empty()
    }
}

impl Default for ToolExecutor {
    fn default() -> Self {
        Self::new()
    }
}