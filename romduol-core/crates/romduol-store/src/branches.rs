//! Branch management module
//!
//! Re-exports the Database methods for branch operations.

use crate::Database;
use romduol_types::store::BranchRow;
use romduol_types::RomduolError;

impl Database {
    /// Create a new branch
    pub async fn create_branch(&self, branch: &BranchRow) -> Result<(), RomduolError> {
        self.create_branch(branch).await
    }

    /// Get all branches for a session
    pub async fn get_branches(&self, session_id: &str) -> Result<Vec<BranchRow>, RomduolError> {
        self.get_branches(session_id).await
    }
}