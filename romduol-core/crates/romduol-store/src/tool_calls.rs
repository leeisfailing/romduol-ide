//! Tool call management module
//!
//! Re-exports the Database methods for tool call operations.

use crate::Database;
use romduol_types::store::ToolCallRow;
use romduol_types::RomduolError;

impl Database {
    /// Record a tool call
    pub async fn record_tool_call(&self, call: &ToolCallRow) -> Result<(), RomduolError> {
        self.record_tool_call(call).await
    }

    /// Get tool calls for a message
    pub async fn get_tool_calls_for_message(&self, message_id: &str) -> Result<Vec<ToolCallRow>, RomduolError> {
        self.get_tool_calls_for_message(message_id).await
    }
}