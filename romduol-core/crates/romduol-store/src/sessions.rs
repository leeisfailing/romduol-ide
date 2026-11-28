//! Session management module
//!
//! Re-exports the Database methods for session operations.

use crate::Database;
use romduol_types::store::SessionRow;
use romduol_types::RomduolError;

impl Database {
    /// Save or update a session
    pub async fn save_session(
        &self,
        session: &SessionRow,
    ) -> Result<(), RomduolError> {
        self.save_session(session).await
    }

    /// Get a session by ID
    pub async fn get_session(&self, id: &str) -> Result<Option<SessionRow>, RomduolError> {
        self.get_session(id).await
    }

    /// List all sessions
    pub async fn list_sessions(&self) -> Result<Vec<SessionRow>, RomduolError> {
        self.list_sessions().await
    }

    /// Soft delete a session
    pub async fn delete_session(&self, id: &str) -> Result<(), RomduolError> {
        self.delete_session(id).await
    }

    /// Create a new empty session
    pub async fn create_empty_session(
        &self,
        name: &str,
        mode: &str,
        provider_id: &str,
        model_id: &str,
    ) -> Result<SessionRow, RomduolError> {
        self.create_empty_session(name, mode, provider_id, model_id).await
    }
}