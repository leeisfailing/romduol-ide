//! Attached files management module
//!
//! Re-exports the Database methods for attached file operations.

use crate::Database;
use romduol_types::store::AttachedFileRow;
use romduol_types::RomduolError;

impl Database {
    /// Add an attached file
    pub async fn add_attached_file(&self, file: &AttachedFileRow) -> Result<(), RomduolError> {
        self.add_attached_file(file).await
    }

    /// Get attached files for a session
    pub async fn get_attached_files(&self, session_id: &str) -> Result<Vec<AttachedFileRow>, RomduolError> {
        self.get_attached_files(session_id).await
    }
}