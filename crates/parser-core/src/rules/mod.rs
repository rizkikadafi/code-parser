//! Rule loading and management system for ast-grep

pub mod engine;
pub mod loader;

// Re-export the main types
pub use engine::{
    extract_all_env_vars, filter_matches_by_rule_id, group_matches_by_rule_id, run_rules, EnvNode,
    MatchInfo, RuleEngine,
};
pub use loader::{RuleLoader, RuleSet};

use crate::{parser::SupportedLanguage, Error, Result};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Represents a collection of rules for a specific language
pub struct LanguageRules {
    /// The target language
    pub language: SupportedLanguage,

    /// Rule definitions grouped by category
    pub rule_sets: HashMap<String, RuleSet>,

    /// Metadata about when rules were loaded
    pub loaded_at: Option<std::time::SystemTime>,
}

impl LanguageRules {
    /// Create a new empty language rules collection
    pub fn new(language: SupportedLanguage) -> Self {
        Self {
            language,
            rule_sets: HashMap::new(),
            loaded_at: Some(std::time::SystemTime::now()),
        }
    }

    /// Add a rule set
    pub fn add_rule_set(&mut self, name: String, rule_set: RuleSet) {
        self.rule_sets.insert(name, rule_set);
    }

    /// Get a rule set by name
    pub fn get_rule_set(&self, name: &str) -> Option<&RuleSet> {
        self.rule_sets.get(name)
    }

    /// Get all rules as a flat vector
    pub fn all_rules(&self) -> Vec<&RuleConfig<SupportLang>> {
        match self.language {
            SupportedLanguage::Ruby => {
                // For Ruby, get rules from the new ruby_ast system
                let ruby_rules = &*crate::ruby::ruby_ast::RULES_CONFIG;
                ruby_rules.iter().collect()
            }
            _ => {
                panic!("Language {:?} is not supported yet", self.language);
            }
        }
    }

    /// Get rules by category
    pub fn rules_by_category(&self, category: &str) -> Vec<&RuleConfig<SupportLang>> {
        self.rule_sets
            .get(category)
            .map(|set| set.rules.iter().collect())
            .unwrap_or_default()
    }

    /// Check if any rules are loaded
    pub fn has_rules(&self) -> bool {
        match self.language {
            SupportedLanguage::Ruby => {
                // For Ruby, check the ruby_ast system
                let ruby_rules = &*crate::ruby::ruby_ast::RULES_CONFIG;
                !ruby_rules.is_empty()
            }
            _ => {
                panic!("Language {:?} is not supported yet", self.language);
            }
        }
    }

    /// Get total number of rules
    pub fn rule_count(&self) -> usize {
        match self.language {
            SupportedLanguage::Ruby => {
                // For Ruby, count rules from the ruby_ast system
                let ruby_rules = &*crate::ruby::ruby_ast::RULES_CONFIG;
                ruby_rules.len()
            }
            _ => {
                panic!("Language {:?} is not supported yet", self.language);
            }
        }
    }
}

/// Manages rules for multiple languages
#[derive(Default)]
pub struct RuleManager {
    /// Language-specific rules
    languages: HashMap<SupportedLanguage, LanguageRules>,
}

impl RuleManager {
    /// Create a new rule manager
    pub fn new() -> Self {
        Self::default()
    }

    /// Load rules for a specific language using embedded rules
    pub fn load_language_rules(&mut self, language: SupportedLanguage) -> Result<()> {
        match language {
            SupportedLanguage::Ruby => {
                // For Ruby, we indicate that rules are available via the new ruby_ast system
                // The actual rules are accessed directly via crate::ruby::ruby_ast::RULES_CONFIG
                let lang_rules = LanguageRules::new(language);
                self.languages.insert(language, lang_rules);
                Ok(())
            }
            _ => Err(Error::RuleLoading(format!(
                "No embedded rules available for language: {}",
                language
            ))),
        }
    }

    /// Get rules for a language
    pub fn get_language_rules(&self, language: SupportedLanguage) -> Option<&LanguageRules> {
        self.languages.get(&language)
    }

    /// Get rules for a language, loading them if not already loaded
    pub fn get_or_load_language_rules(
        &mut self,
        language: SupportedLanguage,
    ) -> Result<&LanguageRules> {
        if !self.languages.contains_key(&language) {
            self.load_language_rules(language)?;
        }
        self.languages
            .get(&language)
            .ok_or_else(|| Error::RuleLoading(format!("Failed to load rules for {}", language)))
    }

    /// Check if rules are loaded for a language
    pub fn has_language_rules(&self, language: SupportedLanguage) -> bool {
        self.languages
            .get(&language)
            .map(|rules| rules.has_rules())
            .unwrap_or(false)
    }

    /// Get all supported languages that have rules loaded
    pub fn supported_languages(&self) -> Vec<SupportedLanguage> {
        self.languages
            .iter()
            .filter(|(_, rules)| rules.has_rules())
            .map(|(lang, _)| *lang)
            .collect()
    }

    /// Clear all loaded rules
    pub fn clear(&mut self) {
        self.languages.clear();
    }

    /// Reload rules for a specific language
    pub fn reload_language_rules(&mut self, language: SupportedLanguage) -> Result<()> {
        self.languages.remove(&language);
        self.load_language_rules(language)
    }

    /// Get statistics about loaded rules
    pub fn stats(&self) -> RuleStats {
        let mut stats = RuleStats::default();
        for (lang, rules) in &self.languages {
            stats.languages_loaded += 1;
            stats.total_rules += rules.rule_count();
            stats.by_language.insert(*lang, rules.rule_count());
        }
        stats
    }
}

/// Statistics about loaded rules
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RuleStats {
    /// Number of languages with loaded rules
    pub languages_loaded: usize,

    /// Total number of rules across all languages
    pub total_rules: usize,

    /// Rule count by language
    pub by_language: HashMap<SupportedLanguage, usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_language_rules_creation() {
        let rules = LanguageRules::new(SupportedLanguage::Ruby);
        assert_eq!(rules.language, SupportedLanguage::Ruby);
        // For Ruby, rules are always available via the global ruby_ast system
        assert!(rules.has_rules());
        assert_eq!(rules.rule_count(), 1); // definitions only
                                           // Local rule sets should still be empty
        assert!(rules.rule_sets.is_empty());
    }

    #[test]
    fn test_rule_manager_creation() {
        let manager = RuleManager::new();
        assert_eq!(manager.supported_languages().len(), 0);
    }

    #[test]
    fn test_rule_manager_embedded_loading() {
        let mut manager = RuleManager::new();
        assert!(manager.load_language_rules(SupportedLanguage::Ruby).is_ok());
        assert!(manager.has_language_rules(SupportedLanguage::Ruby));
    }

    #[test]
    fn test_rule_stats() {
        let manager = RuleManager::new();
        let stats = manager.stats();
        assert_eq!(stats.languages_loaded, 0);
        assert_eq!(stats.total_rules, 0);
    }

    #[test]
    fn test_ruby_rules_loading() {
        let mut manager = RuleManager::new();

        // Test loading rules for Ruby (using new ruby_ast system)
        assert!(manager.load_language_rules(SupportedLanguage::Ruby).is_ok());

        let _lang_rules = manager.get_language_rules(SupportedLanguage::Ruby).unwrap();
        // With the new system, we can verify Ruby rules are available via ruby_ast
        let ruby_rules = &*crate::ruby::ruby_ast::RULES_CONFIG;
        assert!(!ruby_rules.is_empty());
        assert_eq!(ruby_rules.len(), 1); // definitions only

        // Test that unsupported languages fail
        assert!(manager
            .load_language_rules(SupportedLanguage::Python)
            .is_err());
    }

    #[test]
    fn test_ruby_rules_functionality() {
        let mut manager = RuleManager::new();

        // Test that Ruby rules work with the new system
        assert!(manager.load_language_rules(SupportedLanguage::Ruby).is_ok());

        // Verify we can access the ruby rules directly
        let ruby_rules = &*crate::ruby::ruby_ast::RULES_CONFIG;
        assert!(!ruby_rules.is_empty());

        // Verify rule IDs
        let rule_ids: Vec<_> = ruby_rules.iter().map(|r| &r.id).collect();
        assert!(rule_ids.contains(&&"ruby-definitions".to_string()));
    }
}
