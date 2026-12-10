use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct MizanConfig {
    pub project: ProjectConfig,
    pub lean: LeanConfig,
    pub storage: StorageConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectConfig {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LeanConfig {
    pub project_dir: PathBuf,
    pub library: String,
    pub module: String,
    pub theorem: String,
    pub allowed_axioms: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StorageConfig {
    pub database: PathBuf,
}

impl MizanConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        let source = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let config: Self = toml::from_str(&source)
            .map_err(|error| format!("invalid MIZAN configuration: {error}"))?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), String> {
        if self.project.name.trim().is_empty() {
            return Err("project.name must not be empty".into());
        }
        validate_relative_path(&self.lean.project_dir, "lean.project_dir")?;
        validate_relative_path(&self.storage.database, "storage.database")?;
        validate_lean_name(&self.lean.library, "lean.library")?;
        validate_lean_name(&self.lean.module, "lean.module")?;
        validate_lean_name(&self.lean.theorem, "lean.theorem")?;

        let mut seen = std::collections::HashSet::new();
        for axiom in &self.lean.allowed_axioms {
            validate_lean_name(axiom, "lean.allowed_axioms[]")?;
            if !seen.insert(axiom) {
                return Err(format!("duplicate allowlisted axiom: {axiom}"));
            }
        }
        Ok(())
    }
}

fn validate_relative_path(path: &Path, field: &str) -> Result<(), String> {
    if path.as_os_str().is_empty() || path.is_absolute() {
        return Err(format!("{field} must be a non-empty relative path"));
    }
    if path.components().any(|part| {
        matches!(part, Component::ParentDir | Component::RootDir | Component::Prefix(_))
    }) {
        return Err(format!("{field} must not escape the engine directory"));
    }
    Ok(())
}

pub fn validate_lean_name(name: &str, field: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.split('.').all(|segment| {
            let mut chars = segment.chars();
            let Some(first) = chars.next() else {
                return false;
            };
            (first == '_' || first.is_ascii_alphabetic())
                && chars.all(|ch| ch == '_' || ch == '\'' || ch.is_ascii_alphanumeric())
        });
    if valid {
        Ok(())
    } else {
        Err(format!("{field} is not a supported Lean identifier: {name}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_project_configuration() {
        let source = r#"
[project]
name = "MIZAN"

[lean]
project_dir = "lean"
library = "Mizan"
module = "Mizan.Main"
theorem = "sum_of_naturals"
allowed_axioms = ["propext", "Classical.choice", "Quot.sound"]

[storage]
database = ".mizan/ledger.sqlite3"
"#;
        let parsed: MizanConfig = toml::from_str(source).unwrap();
        parsed.validate().unwrap();
    }

    #[test]
    fn rejects_parent_directory_escape() {
        assert!(validate_relative_path(Path::new("../outside"), "lean.project_dir").is_err());
    }

    #[test]
    fn rejects_malformed_lean_identifiers() {
        assert!(validate_lean_name("Mizan.Main; #eval", "lean.module").is_err());
        assert!(validate_lean_name("Mizan..Main", "lean.module").is_err());
    }
}
