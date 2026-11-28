//! Activity log module
//!
//! Re-exports the Database methods for activity log operations.

use crate::Database;
use romduol_types::store::ActivityLogRow;
use romduol_types::RomduolError;

impl Database {
    /// Log an activity event
    pub async fn log_activity(&self, activity: &ActivityLogRow) -> Result<(), RomduolError> {
        self.log_activity(activity).await
    }

    /// Get activity log for a session
    pub async fn get_activity_log(&self, session_id: &str) -> Result<Vec<ActivityLogRow>, RomduolError> {
        self.get_activity_log(session_id).await
    }
}