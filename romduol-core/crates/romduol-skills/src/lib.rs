//! Skills System: parses SKILL.md files and executes skill workflows

use romduol_types::skills::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use tracing::{debug, info};

/// Metadata block at the top of a SKILL.md file
#[derive(Debug, Deserialize)]
struct SkillFrontmatter {
    name: String,
    description: String,
    version: Option<String>,
    author: Option<String>,
    icon: Option<String>,
    tags: Option<Vec<String>>,
    trigger: Option<SkillTriggerType>,
    category: Option<String>,
    arguments: Option<Vec<ArgumentDef>>,
    requires: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct ArgumentDef {
    name: String,
    label: String,
    description: String,
    #[serde(rename = "type")]
    arg_type: String,
    default: Option<serde_json::Value>,
    required: Option<bool>,
    #[serde(rename = "enum")]
    enum_values: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Deserialize)]
enum SkillTriggerType {
    Manual,
    Keyword { keywords: Vec<String> },
    Selection,
}

/// Skill parser for SKILL.md files
pub struct SkillParser;

impl SkillParser {
    pub fn parse(path: &Path) -> anyhow::Result<SkillManifest> {
        let content = std::fs::read_to_string(path)?;
        info!(path = %path.display(), "Parsing skill file");
        debug!(content_lines = content.lines().count(), "Skill content length");

        // TODO: Implement full SKILL.md parser with YAML frontmatter and step extraction
        // For now return a minimal manifest
        let id = path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();

        Ok(SkillManifest {
            id: id.clone(),
            name: id,
            description: "Auto-discovered skill".to_string(),
            version: "0.1.0".to_string(),
            author: None,
            icon: None,
            tags: vec![],
            entrypoint: SkillEntrypoint {
                label: id.clone(),
                slash_command: Some(format!("/{}", id)),
                description: "A skill discovered from SKILL.md".to_string(),
                icon: None,
            },
            arguments: vec![],
            steps: vec![],
            trigger: SkillTrigger::Manual,
            requires: vec![],
            sandbox: None,
            category: SkillCategory::Other,
        })
    }

    pub fn discover(directory: &Path) -> anyhow::Result<Vec<SkillManifest>> {
        let mut skills = Vec::new();

        if !directory.exists() {
            return Ok(skills);
        }

        for entry in walkdir::WalkDir::new(directory)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.file_name().map(|n| n == "SKILL.md") == Some(true) {
                match Self::parse(path) {
                    Ok(manifest) => skills.push(manifest),
                    Err(e) => {
                        tracing::warn!(path = ?path, error = %e, "Failed to parse skill");
                    }
                }
            }
        }

        info!(skill_count = skills.len(), "Discovered skills");
        Ok(skills)
    }
}