//! Skill management module
//!
//! Re-exports the Database methods for skill operations.

use crate::Database;
use romduol_types::store::SkillRow;
use romduol_types::RomduolError;

impl Database {
    /// Save or update a skill
    pub async fn save_skill(&self, skill: &SkillRow) -> Result<(), RomduolError> {
        self.save_skill(skill).await
    }

    /// Get a skill by ID
    pub async fn get_skill(&self, id: &str) -> Result<Option<SkillRow>, RomduolError> {
        self.get_skill(id).await
    }

    /// List skills (optionally filtered by category)
    pub async fn list_skills(&self, category: Option<&str>) -> Result<Vec<SkillRow>, RomduolError> {
        self.list_skills(category).await
    }
}