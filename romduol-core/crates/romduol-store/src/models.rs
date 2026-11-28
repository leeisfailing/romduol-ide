//! Model management module
//!
//! Re-exports the Database methods for model operations.

use crate::Database;
use romduol_types::store::ModelRow;
use romduol_types::RomduolError;

impl Database {
    /// Save or update a model
    pub async fn save_model(&self, model: &ModelRow) -> Result<(), RomduolError> {
        self.save_model(model).await
    }

    /// Get a model by ID
    pub async fn get_model(&self, id: &str) -> Result<Option<ModelRow>, RomduolError> {
        self.get_model(id).await
    }

    /// List models (optionally filtered by provider)
    pub async fn list_models(&self, provider_id: Option<&str>) -> Result<Vec<ModelRow>, RomduolError> {
        self.list_models(provider_id).await
    }
}