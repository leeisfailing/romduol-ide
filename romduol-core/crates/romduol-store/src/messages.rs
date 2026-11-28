//! Message management module
//!
//! Re-exports the Database methods for message operations.

use crate::Database;
use romduol_types::store::MessageRow;
use romduol_types::RomduolError;

impl Database {
    /// Append a message to a session
    pub async fn append_message(
        &self,
        message: &MessageRow,
    ) -> Result<(), RomduolError> {
        self.append_message(message).await
    }

    /// Get all messages for a session
    pub async fn get_messages(
        &self,
        session_id: &str,
    ) -> Result<Vec<MessageRow>, RomduolError> {
        self.get_messages(session_id).await
    }

    /// Get messages for a specific branch
    pub async fn get_messages_by_branch(
        &self,
        branch_id: &str,
    ) -> Result<Vec<MessageRow>, RomduolError> {
        self.get_messages_by_branch(branch_id).await
    }
}