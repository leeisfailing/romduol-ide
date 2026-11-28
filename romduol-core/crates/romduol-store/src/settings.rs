//! App settings module
//!
//! Re-exports the Database methods for application settings operations.

use crate::Database;
use romduol_types::RomduolError;
use serde_json::Value;

impl Database {
    /// Set a setting value
    pub async fn set_setting(&self, key: &str, value: &Value) -> Result<(), RomduolError> {
        self.set_setting(key, value).await
    }

    /// Get a setting value
    pub async fn get_setting(&self, key: &str) -> Result<Option<Value>, RomduolError> {
        self.get_setting(key).await
    }
}