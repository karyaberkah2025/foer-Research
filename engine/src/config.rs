use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

pub const EXPECTED_PROJECT_DIR: &str = "lean";
pub const EXPECTED_DATABASE: &str = ".mizan/knowledge.sqlite3";
pub const EXPECTED_MODULE: &str = "Mizan.Main";
pub const EXPECTED_THEOREM: &str = "sum_of_naturals";
pub const EXPECTED_LIBRARY: &str = "Mizan";
pub const EXPECTED_STATEMENT: &str =
    "∀ n : Nat, (Finset.range (n + 1)).sum id = n * (n + 1) / 2";
pub const EXPECTED_ALLOWED_AXIOMS: &[&str] = &["propext", "Classical.choice", "Quot.sound"];

#[derive(Debug, Clone, Deserialize)]
pub struct MizanConfig {
    pub project: ProjectConfig,
    pub lean: LeanConfig,
    pub storage: StorageConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectConfig { pub name: String }

#[derive(Debug, Clone, Deserialize)]
pub struct LeanConfig {
    pub project_dir: PathBuf,
    pub library: String,
    pub module: String,
    pub theorem: String,
    pub expected_statement: String,
    pub allowed_axioms: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StorageConfig { pub database: PathBuf }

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
        if self.project.name != "MIZAN" {
            return Err("project.name differs from the compiled MIZAN trust root".into());
        }
        validate_relative_path(&self.lean.project_dir, "lean.project_dir")?;
        validate_relative_path(&self.storage.database, "storage.database")?;
        validate_lean_name(&self.lean.library, "lean.library")?;
        validate_lean_name(&self.lean.module, "lean.module")?;
        validate_lean_name(&self.lean.theorem, "lean.theorem")?;

        if self.lean.project_dir != PathBuf::from(EXPECTED_PROJECT_DIR)
            || self.storage.database != PathBuf::from(EXPECTED_DATABASE)
            || self.lean.library != EXPECTED_LIBRARY
            || self.lean.module != EXPECTED_MODULE
            || self.lean.theorem != EXPECTED_THEOREM
            || self.lean.expected_statement != EXPECTED_STATEMENT
            || self.lean.allowed_axioms.iter().map(String::as_str).collect::<Vec<_>>()
                != EXPECTED_ALLOWED_AXIOMS.to_vec()
        {
            return Err("trusted Lean target/statement/axiom policy differs from the compiled MIZAN trust root".into());
        }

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
    if path.components().any(|part| matches!(part, Component::ParentDir | Component::RootDir | Component::Prefix(_))) {
        return Err(format!("{field} must not escape the engine directory"));
    }
    Ok(())
}

pub fn validate_lean_name(name: &str, field: &str) -> Result<(), String> {
    let valid = !name.is_empty() && name.split('.').all(|segment| {
        let mut chars = segment.chars();
        let Some(first) = chars.next() else { return false; };
        (first == '_' || first.is_ascii_alphabetic())
            && chars.all(|ch| ch == '_' || ch == '\'' || ch.is_ascii_alphanumeric())
    });
    if valid { Ok(()) } else { Err(format!("{field} is not a supported Lean identifier: {name}")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_config() -> MizanConfig {
        toml::from_str(&format!(r#"
[project]
name = "MIZAN"
[lean]
project_dir = "lean"
library = "{}"
module = "{}"
theorem = "{}"
expected_statement = "{}"
allowed_axioms = ["propext", "Classical.choice", "Quot.sound"]
[storage]
database = ".mizan/knowledge.sqlite3"
"#, EXPECTED_LIBRARY, EXPECTED_MODULE, EXPECTED_THEOREM, EXPECTED_STATEMENT)).unwrap()
    }

    #[test]
    fn accepts_compiled_trust_root_configuration() { valid_config().validate().unwrap(); }

    #[test]
    fn rejects_statement_and_target_tampering() {
        let mut config = valid_config();
        config.lean.expected_statement = "True".into();
        assert!(config.validate().is_err());
        let mut config = valid_config();
        config.lean.theorem = "trivial_theorem".into();
        assert!(config.validate().is_err());
        let mut config = valid_config();
        config.lean.allowed_axioms.push("sorryAx".into());
        assert!(config.validate().is_err());
        let mut config = valid_config();
        config.lean.project_dir = PathBuf::from("untrusted-project");
        assert!(config.validate().is_err());
        let mut config = valid_config();
        config.storage.database = PathBuf::from("../outside.sqlite3");
        assert!(config.validate().is_err());
    }

    #[test]
    fn rejects_on_disk_config_tampering_fixture() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/config_tamper.toml");
        assert!(MizanConfig::load(&path).is_err());
    }

    #[test]
    fn rejects_parent_directory_escape_and_malformed_identifiers() {
        assert!(validate_relative_path(Path::new("../outside"), "lean.project_dir").is_err());
        assert!(validate_lean_name("Mizan.Main; #eval", "lean.module").is_err());
        assert!(validate_lean_name("Mizan..Main", "lean.module").is_err());
    }
}
