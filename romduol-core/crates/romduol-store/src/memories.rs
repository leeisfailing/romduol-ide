//! Memory management module
//!
//! Re-exports the Database methods for long-term memory operations.

use crate::Database;
use romduol_types::store::MemoryEntry;
use romduol_types::RomduolError;

impl Database {
    /// Add a new memory entry
    pub async fn add_memory(&self, memory: &MemoryEntry) -> Result<(), RomduolError> {
        self.add_memory(memory).await
    }

    /// Get all memories for a session
    pub async fn get_memories(&self, session_id: &str) -> Result<Vec<MemoryEntry>, RomduolError> {
        self.get_memories(session_id).await
    }

    /// Update memory access time and count
    pub async fn update_memory_access(&self, id: &str) -> Result<(), RomduolError> {
        self.update_memory_access(id).await
    }
}