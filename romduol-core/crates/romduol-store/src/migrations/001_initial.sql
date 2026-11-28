-- Romduol IDE Initial Database Schema
-- Version: 1
-- Description: Core tables for sessions, messages, tools, providers, models, MCP servers, skills, memories, and settings

-- ──────────────────────────── Migration version table ────────────────────────────
CREATE TABLE IF NOT EXISTS schema_migrations (
    version     INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    applied_at  TEXT NOT NULL DEFAULT (datetime('now'))
);

-- ──────────────────────────── Sessions ────────────────────────────
CREATE TABLE IF NOT EXISTS sessions (
    id                   TEXT PRIMARY KEY,          -- UUID v7
    name                 TEXT NOT NULL,
    mode                 TEXT NOT NULL CHECK (mode IN ('IDE', 'AGENT')),
    state                TEXT NOT NULL CHECK (state IN ('Created', 'Loading', 'Ready', 'Busy', 'Done', 'Error')),
    provider_id          TEXT NOT NULL,
    model_id             TEXT NOT NULL,
    context_max_tokens   INTEGER,
    settings             TEXT NOT NULL DEFAULT '{}',  -- JSON
    metadata             TEXT NOT NULL DEFAULT '{}',  -- JSON
    created_at           TEXT NOT NULL,              -- ISO8601
    updated_at           TEXT NOT NULL,              -- ISO8601
    deleted_at           TEXT                        -- ISO8601, soft delete
);

CREATE INDEX IF NOT EXISTS idx_sessions_updated ON sessions(updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_sessions_mode ON sessions(mode);

-- ──────────────────────────── Messages ────────────────────────────
CREATE TABLE IF NOT EXISTS messages (
    id           TEXT PRIMARY KEY,          -- UUID v7
    session_id   TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    role         TEXT NOT NULL CHECK (role IN ('USER', 'ASSISTANT', 'SYSTEM', 'TOOL')),
    content      TEXT NOT NULL,              -- JSON MessageContent
    branch_id    TEXT NOT NULL,              -- UUID
    parent_id    TEXT,                       -- UUID, nullable
    model        TEXT,                       -- model identifier
    token_count  INTEGER,
    duration_ms  INTEGER,
    created_at   TEXT NOT NULL               -- ISO8601
);

CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);
CREATE INDEX IF NOT EXISTS idx_messages_branch ON messages(branch_id);
CREATE INDEX IF NOT EXISTS idx_messages_created ON messages(created_at);

-- ──────────────────────────── Branches ────────────────────────────
CREATE TABLE IF NOT EXISTS branches (
    id                   TEXT PRIMARY KEY,   -- UUID
    session_id           TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    name                 TEXT NOT NULL,
    parent_branch_id     TEXT,               -- UUID, nullable
    base_message_id      TEXT,               -- UUID, nullable
    created_at           TEXT NOT NULL       -- ISO8601
);

CREATE INDEX IF NOT EXISTS idx_branches_session ON branches(session_id);

-- ──────────────────────────── Tool Calls ────────────────────────────
CREATE TABLE IF NOT EXISTS tool_calls (
    id            TEXT PRIMARY KEY,          -- UUID v7
    message_id    TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    call_id       TEXT NOT NULL,
    tool_name     TEXT NOT NULL,
    arguments     TEXT NOT NULL,              -- JSON
    result        TEXT NOT NULL,              -- JSON
    success       INTEGER NOT NULL CHECK (success IN (0, 1)),
    error         TEXT,
    created_at    TEXT NOT NULL               -- ISO8601
);

CREATE INDEX IF NOT EXISTS idx_tool_calls_message ON tool_calls(message_id);

-- ──────────────────────────── Attached Files ────────────────────────────
CREATE TABLE IF NOT EXISTS attached_files (
    id              TEXT PRIMARY KEY,          -- UUID v7
    session_id      TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    path            TEXT NOT NULL,
    content_hash    TEXT,
    language_id     TEXT,
    added_at        TEXT NOT NULL              -- ISO8601
);

CREATE INDEX IF NOT EXISTS idx_attached_files_session ON attached_files(session_id);

-- ──────────────────────────── Memories (Long-term) ────────────────────────────
CREATE TABLE IF NOT EXISTS memories (
    id                TEXT PRIMARY KEY,          -- UUID v7
    session_id        TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    category          TEXT NOT NULL CHECK (category IN ('fact', 'preference', 'reminder', 'context')),
    title             TEXT NOT NULL,
    content           TEXT NOT NULL,
    relevance_score   REAL NOT NULL DEFAULT 1.0, -- 0.0–1.0
    created_at        TEXT NOT NULL,             -- ISO8601
    last_accessed     TEXT NOT NULL,             -- ISO8601
    access_count      INTEGER NOT NULL DEFAULT 0,
    expires_at        TEXT                       -- ISO8601, nullable
);

CREATE INDEX IF NOT EXISTS idx_memories_session ON memories(session_id);
CREATE INDEX IF NOT EXISTS idx_memories_category ON memories(category);
CREATE INDEX IF NOT EXISTS idx_memories_relevance ON memories(relevance_score DESC);

-- ──────────────────────────── Providers ────────────────────────────
CREATE TABLE IF NOT EXISTS providers (
    id                   TEXT PRIMARY KEY,          -- provider id (e.g., "anthropic", "openai", "ollama")
    name                 TEXT NOT NULL,
    api_key_encrypted    TEXT,                      -- encrypted with ring
    base_url             TEXT,
    config_json          TEXT NOT NULL DEFAULT '{}', -- JSON
    enabled              INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at           TEXT NOT NULL,             -- ISO8601
    updated_at           TEXT NOT NULL              -- ISO8601
);

-- ──────────────────────────── Models ────────────────────────────
CREATE TABLE IF NOT EXISTS models (
    id                          TEXT PRIMARY KEY,          -- model id (e.g., "claude-3-5-sonnet")
    provider_id                 TEXT NOT NULL REFERENCES providers(id) ON DELETE CASCADE,
    name                        TEXT NOT NULL,
    max_context_tokens          INTEGER NOT NULL,
    supports_streaming          INTEGER NOT NULL DEFAULT 1 CHECK (supports_streaming IN (0, 1)),
    supports_tools              INTEGER NOT NULL DEFAULT 0 CHECK (supports_tools IN (0, 1)),
    supports_vision             INTEGER NOT NULL DEFAULT 0 CHECK (supports_vision IN (0, 1)),
    supports_reasoning          INTEGER NOT NULL DEFAULT 0 CHECK (supports_reasoning IN (0, 1)),
    pricing_input_per_million   REAL,
    pricing_output_per_million  REAL,
    cached                      INTEGER NOT NULL DEFAULT 0 CHECK (cached IN (0, 1)),
    created_at                  TEXT NOT NULL              -- ISO8601
);

CREATE INDEX IF NOT EXISTS idx_models_provider ON models(provider_id);

-- ──────────────────────────── MCP Servers ────────────────────────────
CREATE TABLE IF NOT EXISTS mcp_servers (
    id                  TEXT PRIMARY KEY,          -- server id
    name                TEXT NOT NULL,
    transport_type      TEXT NOT NULL CHECK (transport_type IN ('stdio', 'sse', 'websocket')),
    transport_config    TEXT NOT NULL,              -- JSON
    enabled             INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    timeout_ms          INTEGER NOT NULL DEFAULT 30000,
    max_retries         INTEGER NOT NULL DEFAULT 3,
    sandbox_json        TEXT NOT NULL DEFAULT '{}', -- JSON
    connected           INTEGER NOT NULL DEFAULT 0 CHECK (connected IN (0, 1)),
    last_error          TEXT,
    created_at          TEXT NOT NULL,              -- ISO8601
    updated_at          TEXT NOT NULL               -- ISO8601
);

-- ──────────────────────────── MCP Tools (cached index) ────────────────────────────
CREATE TABLE IF NOT EXISTS mcp_tools (
    id              TEXT PRIMARY KEY,              -- UUID v7
    server_id       TEXT NOT NULL REFERENCES mcp_servers(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    description     TEXT NOT NULL,
    input_schema    TEXT NOT NULL,                 -- JSON Schema
    created_at      TEXT NOT NULL                  -- ISO8601
);

CREATE INDEX IF NOT EXISTS idx_mcp_tools_server ON mcp_tools(server_id);

-- ──────────────────────────── Skills ────────────────────────────
CREATE TABLE IF NOT EXISTS skills (
    id                  TEXT PRIMARY KEY,          -- skill id
    name                TEXT NOT NULL,
    description         TEXT NOT NULL,
    manifest_json       TEXT NOT NULL,              -- full SkillManifest as JSON
    source_path         TEXT NOT NULL,              -- path to SKILL.md
    version             TEXT NOT NULL,
    category            TEXT NOT NULL,
    enabled             INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    installed_at        TEXT NOT NULL               -- ISO8601
);

CREATE INDEX IF NOT EXISTS idx_skills_category ON skills(category);

-- ──────────────────────────── Activity Log ────────────────────────────
CREATE TABLE IF NOT EXISTS activity_log (
    id              TEXT PRIMARY KEY,              -- UUID v7
    session_id      TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    event_type      TEXT NOT NULL,                 -- "message_sent" | "tool_called" | "model_switched" | "cost_incurred"
    event_data      TEXT NOT NULL,                 -- JSON
    created_at      TEXT NOT NULL                  -- ISO8601
);

CREATE INDEX IF NOT EXISTS idx_activity_session ON activity_log(session_id);
CREATE INDEX IF NOT EXISTS idx_activity_type ON activity_log(event_type);
CREATE INDEX IF NOT EXISTS idx_activity_created ON activity_log(created_at);

-- ──────────────────────────── App Settings ────────────────────────────
CREATE TABLE IF NOT EXISTS app_settings (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL,                     -- JSON
    updated_at  TEXT NOT NULL                      -- ISO8601
);

-- ──────────────────────────── Record initial migration ────────────────────────────
INSERT INTO schema_migrations (version, name, applied_at)
VALUES (1, 'initial', datetime('now'));