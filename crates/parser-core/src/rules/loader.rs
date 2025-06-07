//! YAML rule file loader

use crate::{parser::SupportedLanguage, Error, Result};
use ast_grep_config::{from_yaml_string, GlobalRules, RuleConfig};
use ast_grep_language::SupportLang;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// A collection of rules with metadata
pub struct RuleSet {
    /// The actual rule configurations
    pub rules: Vec<RuleConfig<SupportLang>>,

    /// Name/category of this rule set
    pub name: String,

    /// Source file path
    pub source_file: Option<PathBuf>,

    /// When the rules were loaded
    pub loaded_at: std::time::SystemTime,
}

impl RuleSet {
    /// Create a new rule set
    pub fn new(name: String, rules: Vec<RuleConfig<SupportLang>>) -> Self {
        Self {
            rules,
            name,
            source_file: None,
            loaded_at: std::time::SystemTime::now(),
        }
    }

    /// Check if the rule set is empty
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Get the number of rules in this set
    pub fn len(&self) -> usize {
        self.rules.len()
    }
}

/// Loads ast-grep rules from YAML files
pub struct RuleLoader {
    /// Global rule configuration
    globals: GlobalRules,
}

impl Default for RuleLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl RuleLoader {
    /// Create a new rule loader
    pub fn new() -> Self {
        Self {
            globals: GlobalRules::default(),
        }
    }

    /// Load all YAML files from a directory
    pub fn load_from_directory<P: AsRef<Path>>(
        &self,
        directory: P,
        expected_language: SupportedLanguage,
    ) -> Result<HashMap<String, RuleSet>> {
        let dir_path = directory.as_ref();

        if !dir_path.exists() {
            return Err(Error::RuleLoading(format!(
                "Directory does not exist: {}",
                dir_path.display()
            )));
        }

        let mut rule_sets = HashMap::new();

        // Read directory entries
        let entries = fs::read_dir(dir_path).map_err(|e| {
            Error::RuleLoading(format!(
                "Failed to read directory {}: {}",
                dir_path.display(),
                e
            ))
        })?;

        for entry in entries {
            let entry = entry.map_err(|e| {
                Error::RuleLoading(format!("Failed to read directory entry: {}", e))
            })?;

            let path = entry.path();

            // Only process YAML files
            if path.extension().and_then(|s| s.to_str()) == Some("yaml")
                || path.extension().and_then(|s| s.to_str()) == Some("yml")
            {
                match self.load_file(&path, expected_language) {
                    Ok(rule_set) => {
                        if !rule_set.is_empty() {
                            rule_sets.insert(rule_set.name.clone(), rule_set);
                        }
                    }
                    Err(e) => {
                        tracing::error!("Failed to load rule file {}: {}", path.display(), e);
                    }
                }
            }
        }

        Ok(rule_sets)
    }

    /// Load a single YAML rule file
    pub fn load_file<P: AsRef<Path>>(
        &self,
        file_path: P,
        expected_language: SupportedLanguage,
    ) -> Result<RuleSet> {
        let path = file_path.as_ref();
        let content = fs::read_to_string(path)
            .map_err(|e| Error::RuleLoading(format!("Failed to read {}: {}", path.display(), e)))?;

        let file_stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();

        let mut rule_set = self.parse_yaml_content(&content, expected_language, file_stem)?;
        rule_set.source_file = Some(path.to_path_buf());

        Ok(rule_set)
    }

    /// Parse YAML content into a RuleSet
    pub fn parse_yaml_content(
        &self,
        content: &str,
        expected_language: SupportedLanguage,
        name: String,
    ) -> Result<RuleSet> {
        let target_lang = expected_language.to_support_lang();

        let parsed_rules = from_yaml_string::<SupportLang>(content, &self.globals)
            .map_err(|e| Error::RuleLoading(format!("Failed to parse YAML: {}", e)))?;

        // Filter rules to only include those for the expected language
        let filtered_rules: Vec<RuleConfig<SupportLang>> = parsed_rules
            .into_iter()
            .filter(|rule| rule.language == target_lang)
            .collect();

        Ok(RuleSet::new(name, filtered_rules))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rule_set_creation() {
        let rule_set = RuleSet::new("test".to_string(), Vec::new());
        assert_eq!(rule_set.name, "test");
        assert!(rule_set.is_empty());
        assert_eq!(rule_set.len(), 0);
    }

    #[test]
    fn test_rule_loader_creation() {
        let _loader = RuleLoader::new();
        assert!(true);
    }
}
