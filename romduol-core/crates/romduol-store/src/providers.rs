//! Provider management module
//!
//! Re-exports the Database methods for provider operations.

use crate::Database;
use romduol_types::store::ProviderRow;
use romduol_types::RomduolError;

impl Database {
    /// Save or update a provider
    pub async fn save_provider(&self, provider: &ProviderRow) -> Result<(), RomduolError> {
        self.save_provider(provider).await
    }

    /// Get a provider by ID
    pub async fn get_provider(&self, id: &str) -> Result<Option<ProviderRow>, RomduolError> {
        self.get_provider(id).await
    }

    /// List all enabled providers
    pub async fn list_providers(&self) -> Result<Vec<ProviderRow>, RomduolError> {
        self.list_providers().await
    }
}