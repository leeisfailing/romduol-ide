use std::time::SystemTime;

use chrono::{DateTime, Utc};
use romduol_types::store::{
    ActivityLogRow, AppSettingsRow, AttachedFileRow, BranchRow, MCPTraitRow, MemoryEntry,
    MessageRow, ModelRow, MCPServerRow, ProviderRow, SessionRow, SkillRow, ToolCallRow,
};
use sqlx::{SqlitePool, Row};
use uuid::Uuid;

// ─── Helper ───────────────────────────────────────────────────────────────────

fn now() -> DateTime<Utc> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| DateTime::<Utc>::from(d))
        .unwrap_or_default()
}

// ─── Database ──────────────────────────────────────────────────────────────────

pub struct Database {
    pool: SqlitePool,
}

impl Database {
    /// Get a reference to the underlying SQLite pool
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

impl Database {
    /// Open (or create) the SQLite database at *path* and run migrations.
    pub async fn new(path: &str) -> Result<Self, romduol_types::RomduolError> {
        let pool = SqlitePool::connect(path)
            .await
            .map_err(romduol_types::RomduolError::Store)?;

        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(romduol_types::RomduolError::Store)?;

        Ok(Self { pool })
    }

    // ── Sessions ──────────────────────────────────────────────────────────

    pub async fn save_session(
        &self,
        session: &SessionRow,
    ) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO sessions (id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name            = excluded.name,
                mode            = excluded.mode,
                state           = excluded.state,
                provider_id     = excluded.provider_id,
                model_id        = excluded.model_id,
                context_max_tokens = excluded.context_max_tokens,
                settings        = excluded.settings,
                metadata        = excluded.metadata,
                updated_at      = excluded.updated_at,
                deleted_at      = excluded.deleted_at
            "#,
        )
        .bind(session.id.to_string())
        .bind(&session.name)
        .bind(&session.mode)
        .bind(&session.state)
        .bind(&session.provider_id)
        .bind(&session.model_id)
        .bind(session.context_max_tokens.map(|v| v as i64))
        .bind(serde_json::to_string(&session.settings).unwrap_or_default())
        .bind(serde_json::to_string(&session.metadata).unwrap_or_default())
        .bind(session.created_at.to_rfc3339())
        .bind(session.updated_at.to_rfc3339())
        .bind(session.deleted_at.map(|d| d.to_rfc3339()))
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_session(&self, id: &str) -> Result<Option<SessionRow>, romduol_types::RomduolError> {
        let row = sqlx::query_as::<_, SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE id = ? AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(row)
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, SessionRow>(
            "SELECT id, name, mode, state, provider_id, model_id, context_max_tokens, settings, metadata, created_at, updated_at, deleted_at FROM sessions WHERE deleted_at IS NULL ORDER BY updated_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    pub async fn delete_session(&self, id: &str) -> Result<(), romduol_types::RomduolError> {
        let ts = now().to_rfc3339();
        sqlx::query("UPDATE sessions SET deleted_at = ?, updated_at = ? WHERE id = ?")
            .bind(&ts)
            .bind(&ts)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(romduol_types::RomduolError::Store)?;
        Ok(())
    }

    // ── Messages ──────────────────────────────────────────────────────────

    pub async fn append_message(
        &self,
        message: &MessageRow,
    ) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO messages (id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(message.id.to_string())
        .bind(message.session_id.to_string())
        .bind(&message.role)
        .bind(serde_json::to_string(&message.content).unwrap_or_default())
        .bind(message.branch_id.to_string())
        .bind(message.parent_id.map(|u| u.to_string()))
        .bind(&message.model)
        .bind(message.token_count.map(|v| v as i64))
        .bind(message.duration_ms.map(|v| v as i64))
        .bind(message.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_messages(
        &self,
        session_id: &str,
    ) -> Result<Vec<MessageRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE session_id = ? ORDER BY created_at ASC",
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    pub async fn get_messages_by_branch(
        &self,
        branch_id: &str,
    ) -> Result<Vec<MessageRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, MessageRow>(
            "SELECT id, session_id, role, content, branch_id, parent_id, model, token_count, duration_ms, created_at FROM messages WHERE branch_id = ? ORDER BY created_at ASC",
        )
        .bind(branch_id)
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    // ── Branches ──────────────────────────────────────────────────────────

    pub async fn create_branch(
        &self,
        branch: &BranchRow,
    ) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO branches (id, session_id, name, parent_branch_id, base_message_id, created_at)
            VALUES (?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(branch.id.to_string())
        .bind(branch.session_id.to_string())
        .bind(&branch.name)
        .bind(branch.parent_branch_id.map(|u| u.to_string()))
        .bind(branch.base_message_id.map(|u| u.to_string()))
        .bind(branch.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_branches(&self, session_id: &str) -> Result<Vec<BranchRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, BranchRow>(
            "SELECT id, session_id, name, parent_branch_id, base_message_id, created_at FROM branches WHERE session_id = ? ORDER BY created_at ASC",
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    // ── Tool Calls ─────────────────────────────────────────────────────────

    pub async fn record_tool_call(
        &self,
        call: &ToolCallRow,
    ) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO tool_calls (id, message_id, call_id, tool_name, arguments, result, success, error, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(call.id.to_string())
        .bind(call.message_id.to_string())
        .bind(&call.call_id)
        .bind(&call.tool_name)
        .bind(serde_json::to_string(&call.arguments).unwrap_or_default())
        .bind(serde_json::to_string(&call.result).unwrap_or_default())
        .bind(call.success)
        .bind(&call.error)
        .bind(call.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_tool_calls_for_message(&self, message_id: &str) -> Result<Vec<ToolCallRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, ToolCallRow>(
            "SELECT id, message_id, call_id, tool_name, arguments, result, success, error, created_at FROM tool_calls WHERE message_id = ? ORDER BY created_at ASC",
        )
        .bind(message_id)
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    // ── Attached Files ─────────────────────────────────────────────────────

    pub async fn add_attached_file(
        &self,
        file: &AttachedFileRow,
    ) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO attached_files (id, session_id, path, content_hash, language_id, added_at)
            VALUES (?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(file.id.to_string())
        .bind(file.session_id.to_string())
        .bind(&file.path)
        .bind(&file.content_hash)
        .bind(&file.language_id)
        .bind(file.added_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_attached_files(&self, session_id: &str) -> Result<Vec<AttachedFileRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, AttachedFileRow>(
            "SELECT id, session_id, path, content_hash, language_id, added_at FROM attached_files WHERE session_id = ? ORDER BY added_at ASC",
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    // ── Memories ───────────────────────────────────────────────────────────

    pub async fn add_memory(&self, memory: &MemoryEntry) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO memories (id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(memory.id.to_string())
        .bind(memory.session_id.to_string())
        .bind(&memory.category)
        .bind(&memory.title)
        .bind(&memory.content)
        .bind(memory.relevance_score)
        .bind(memory.created_at.to_rfc3339())
        .bind(memory.last_accessed.to_rfc3339())
        .bind(memory.access_count as i64)
        .bind(memory.expires_at.map(|d| d.to_rfc3339()))
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_memories(&self, session_id: &str) -> Result<Vec<MemoryEntry>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, MemoryEntry>(
            "SELECT id, session_id, category, title, content, relevance_score, created_at, last_accessed, access_count, expires_at FROM memories WHERE session_id = ? ORDER BY relevance_score DESC, created_at DESC",
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    pub async fn update_memory_access(&self, id: &str) -> Result<(), romduol_types::RomduolError> {
        let ts = now().to_rfc3339();
        sqlx::query(
            "UPDATE memories SET last_accessed = ?, access_count = access_count + 1 WHERE id = ?",
        )
        .bind(&ts)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    // ── Providers ──────────────────────────────────────────────────────────

    pub async fn save_provider(&self, provider: &ProviderRow) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO providers (id, name, api_key_encrypted, base_url, config_json, enabled, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name              = excluded.name,
                api_key_encrypted = excluded.api_key_encrypted,
                base_url          = excluded.base_url,
                config_json       = excluded.config_json,
                enabled           = excluded.enabled,
                updated_at        = excluded.updated_at
            "#,
        )
        .bind(&provider.id)
        .bind(&provider.name)
        .bind(&provider.api_key_encrypted)
        .bind(&provider.base_url)
        .bind(serde_json::to_string(&provider.config_json).unwrap_or_default())
        .bind(provider.enabled)
        .bind(provider.created_at.to_rfc3339())
        .bind(provider.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_provider(&self, id: &str) -> Result<Option<ProviderRow>, romduol_types::RomduolError> {
        let row = sqlx::query_as::<_, ProviderRow>(
            "SELECT id, name, api_key_encrypted, base_url, config_json, enabled, created_at, updated_at FROM providers WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(row)
    }

    pub async fn list_providers(&self) -> Result<Vec<ProviderRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, ProviderRow>(
            "SELECT id, name, api_key_encrypted, base_url, config_json, enabled, created_at, updated_at FROM providers WHERE enabled = 1 ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    // ── Models ─────────────────────────────────────────────────────────────

    pub async fn save_model(&self, model: &ModelRow) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO models (id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                provider_id               = excluded.provider_id,
                name                      = excluded.name,
                max_context_tokens        = excluded.max_context_tokens,
                supports_streaming        = excluded.supports_streaming,
                supports_tools            = excluded.supports_tools,
                supports_vision           = excluded.supports_vision,
                supports_reasoning        = excluded.supports_reasoning,
                pricing_input_per_million = excluded.pricing_input_per_million,
                pricing_output_per_million= excluded.pricing_output_per_million,
                cached                    = excluded.cached
            "#,
        )
        .bind(&model.id)
        .bind(&model.provider_id)
        .bind(&model.name)
        .bind(model.max_context_tokens as i64)
        .bind(model.supports_streaming)
        .bind(model.supports_tools)
        .bind(model.supports_vision)
        .bind(model.supports_reasoning)
        .bind(model.pricing_input_per_million)
        .bind(model.pricing_output_per_million)
        .bind(model.cached)
        .bind(model.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_model(&self, id: &str) -> Result<Option<ModelRow>, romduol_types::RomduolError> {
        let row = sqlx::query_as::<_, ModelRow>(
            "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(row)
    }

    pub async fn list_models(&self, provider_id: Option<&str>) -> Result<Vec<ModelRow>, romduol_types::RomduolError> {
        let rows = if let Some(pid) = provider_id {
            sqlx::query_as::<_, ModelRow>(
                "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models WHERE provider_id = ? ORDER BY name",
            )
            .bind(pid)
            .fetch_all(&self.pool)
            .await
            .map_err(romduol_types::RomduolError::Store)?
        } else {
            sqlx::query_as::<_, ModelRow>(
                "SELECT id, provider_id, name, max_context_tokens, supports_streaming, supports_tools, supports_vision, supports_reasoning, pricing_input_per_million, pricing_output_per_million, cached, created_at FROM models ORDER BY provider_id, name",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(romduol_types::RomduolError::Store)?
        };

        Ok(rows)
    }

    // ── MCP Servers ────────────────────────────────────────────────────────

    pub async fn save_mcp_server(&self, server: &MCPServerRow) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO mcp_servers (id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name             = excluded.name,
                transport_type   = excluded.transport_type,
                transport_config = excluded.transport_config,
                enabled          = excluded.enabled,
                timeout_ms       = excluded.timeout_ms,
                max_retries      = excluded.max_retries,
                sandbox_json     = excluded.sandbox_json,
                connected        = excluded.connected,
                last_error       = excluded.last_error,
                updated_at       = excluded.updated_at
            "#,
        )
        .bind(&server.id)
        .bind(&server.name)
        .bind(&server.transport_type)
        .bind(serde_json::to_string(&server.transport_config).unwrap_or_default())
        .bind(server.enabled)
        .bind(server.timeout_ms as i64)
        .bind(server.max_retries as i64)
        .bind(serde_json::to_string(&server.sandbox_json).unwrap_or_default())
        .bind(server.connected)
        .bind(&server.last_error)
        .bind(server.created_at.to_rfc3339())
        .bind(server.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_mcp_server(&self, id: &str) -> Result<Option<MCPServerRow>, romduol_types::RomduolError> {
        let row = sqlx::query_as::<_, MCPServerRow>(
            "SELECT id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at FROM mcp_servers WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(row)
    }

    pub async fn list_mcp_servers(&self) -> Result<Vec<MCPServerRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, MCPServerRow>(
            "SELECT id, name, transport_type, transport_config, enabled, timeout_ms, max_retries, sandbox_json, connected, last_error, created_at, updated_at FROM mcp_servers ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    // ── MCP Tools ──────────────────────────────────────────────────────────

    pub async fn save_mcp_tool(&self, tool: &MCPTraitRow) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO mcp_tools (id, server_id, name, description, input_schema, created_at)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                server_id    = excluded.server_id,
                name         = excluded.name,
                description  = excluded.description,
                input_schema = excluded.input_schema
            "#,
        )
        .bind(tool.id.to_string())
        .bind(&tool.server_id)
        .bind(&tool.name)
        .bind(&tool.description)
        .bind(serde_json::to_string(&tool.input_schema).unwrap_or_default())
        .bind(tool.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_mcp_tools(&self, server_id: &str) -> Result<Vec<MCPTraitRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, MCPTraitRow>(
            "SELECT id, server_id, name, description, input_schema, created_at FROM mcp_tools WHERE server_id = ? ORDER BY name",
        )
        .bind(server_id)
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    // ── Skills ─────────────────────────────────────────────────────────────

    pub async fn save_skill(&self, skill: &SkillRow) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO skills (id, name, description, manifest_json, source_path, version, category, enabled, installed_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name           = excluded.name,
                description    = excluded.description,
                manifest_json  = excluded.manifest_json,
                source_path    = excluded.source_path,
                version        = excluded.version,
                category       = excluded.category,
                enabled        = excluded.enabled
            "#,
        )
        .bind(&skill.id)
        .bind(&skill.name)
        .bind(&skill.description)
        .bind(serde_json::to_string(&skill.manifest_json).unwrap_or_default())
        .bind(&skill.source_path)
        .bind(&skill.version)
        .bind(&skill.category)
        .bind(skill.enabled)
        .bind(skill.installed_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_skill(&self, id: &str) -> Result<Option<SkillRow>, romduol_types::RomduolError> {
        let row = sqlx::query_as::<_, SkillRow>(
            "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(row)
    }

    pub async fn list_skills(&self, category: Option<&str>) -> Result<Vec<SkillRow>, romduol_types::RomduolError> {
        let rows = if let Some(cat) = category {
            sqlx::query_as::<_, SkillRow>(
                "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE category = ? AND enabled = 1 ORDER BY name",
            )
            .bind(cat)
            .fetch_all(&self.pool)
            .await
            .map_err(romduol_types::RomduolError::Store)?
        } else {
            sqlx::query_as::<_, SkillRow>(
                "SELECT id, name, description, manifest_json, source_path, version, category, enabled, installed_at FROM skills WHERE enabled = 1 ORDER BY category, name",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(romduol_types::RomduolError::Store)?
        };

        Ok(rows)
    }

    // ── Activity Log ───────────────────────────────────────────────────────

    pub async fn log_activity(&self, activity: &ActivityLogRow) -> Result<(), romduol_types::RomduolError> {
        sqlx::query(
            r#"
            INSERT INTO activity_log (id, session_id, event_type, event_data, created_at)
            VALUES (?, ?, ?, ?, ?)
            "#,
        )
        .bind(activity.id.to_string())
        .bind(activity.session_id.to_string())
        .bind(&activity.event_type)
        .bind(serde_json::to_string(&activity.event_data).unwrap_or_default())
        .bind(activity.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_activity_log(&self, session_id: &str) -> Result<Vec<ActivityLogRow>, romduol_types::RomduolError> {
        let rows = sqlx::query_as::<_, ActivityLogRow>(
            "SELECT id, session_id, event_type, event_data, created_at FROM activity_log WHERE session_id = ? ORDER BY created_at DESC",
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(rows)
    }

    // ── App Settings ───────────────────────────────────────────────────────

    pub async fn set_setting(&self, key: &str, value: &serde_json::Value) -> Result<(), romduol_types::RomduolError> {
        let ts = now().to_rfc3339();
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(serde_json::to_string(value).unwrap_or_default())
        .bind(&ts)
        .execute(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        Ok(())
    }

    pub async fn get_setting(&self, key: &str) -> Result<Option<serde_json::Value>, romduol_types::RomduolError> {
        let row = sqlx::query(
            "SELECT value FROM app_settings WHERE key = ?",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await
        .map_err(romduol_types::RomduolError::Store)?;

        if let Some(r) = row {
            let value_str: String = r.get("value");
            Ok(serde_json::from_str(&value_str).ok())
        } else {
            Ok(None)
        }
    }

    // ── Session Factories ──────────────────────────────────────────────────

    pub async fn create_empty_session(&self, name: &str, mode: &str, provider_id: &str, model_id: &str) -> Result<SessionRow, romduol_types::RomduolError> {
        let id = Uuid::v7();
        let ts = now();

        let session = SessionRow {
            id,
            name: name.to_string(),
            mode: mode.to_string(),
            state: "Ready".to_string(),
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
            context_max_tokens: None,
            settings: serde_json::json!({}),
            metadata: serde_json::json!({}),
            created_at: ts,
            updated_at: ts,
            deleted_at: None,
        };

        self.save_session(&session).await?;
        Ok(session)
    }
}

// ─── Re-export public API ────────────────────────────────────────────────────

pub mod sessions;
pub mod messages;
pub mod memories;
pub mod providers;
pub mod models;
pub mod mcp_servers;
pub mod skills;
pub mod settings;

// These modules provide convenience re-exports; actual implementation is above.