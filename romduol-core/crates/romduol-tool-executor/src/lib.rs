//! Tool Executor: runs LLM-recommended tools with sandboxing

use async_trait::async_trait;
use romduol_types::agent::ToolCall;
use serde_json::Value;
use tracing::debug;

#[derive(Debug, Clone)]
pub enum ToolResult {
    Success { output: Value },
    Error { error: String },
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn input_schema(&self) -> Value;
    async fn execute(&self, args: &Value) -> ToolResult;
}

pub struct ToolExecutor {
    tools: Vec<Box<dyn Tool>>,
}

impl ToolExecutor {
    pub fn new() -> Self {
        Self { tools: Vec::new() }
    }

    pub fn register<T: Tool + 'static>(&mut self, tool: T) {
        self.tools.push(Box::new(tool));
    }

    pub async fn execute_call(&self, call: &ToolCall) -> ToolResult {
        debug!(tool_name = call.name, "Executing tool");

        for tool in &self.tools {
            if tool.name() == call.name {
                return tool.execute(&call.arguments).await;
            }
        }

        ToolResult::Error {
            error: format!("Unknown tool: {}", call.name),
        }
    }

    pub fn list_tools(&self) -> Vec<&dyn Tool> {
        self.tools.iter().map(|t| t.as_ref()).collect()
    }
}