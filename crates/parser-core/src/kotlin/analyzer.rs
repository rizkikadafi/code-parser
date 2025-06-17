use crate::{
    kotlin::{
        definitions::{find_definitions, KotlinDefinitionType},
        fqn::{build_fqn_and_node_indices, KotlinFqn},
    },
    rules::MatchWithNodes,
    AnalysisResult, Analyzer, ParseResult, Result,
};

pub type KotlinAnalyzer = Analyzer<KotlinDefinitionType, KotlinFqn>;

pub type KotlinAnalyzerResult = AnalysisResult<KotlinDefinitionType, KotlinFqn>;

impl KotlinAnalyzer {
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> Result<KotlinAnalyzerResult> {
        let node_fqn_map = build_fqn_and_node_indices(&parser_result.ast);
        let definitions = find_definitions(matches, &node_fqn_map);

        Ok(KotlinAnalyzerResult { definitions })
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        parser::GenericParser, rules::run_rules, DefinitionLookup, LanguageParser, RuleManager,
        SupportedLanguage,
    };

    use super::*;

    #[test]
    fn test_definition_grouping_and_filtering() {
        let analyzer = KotlinAnalyzer::new();
        let fixture_path = "src/kotlin/fixtures/ComprehensiveKotlinDefinitions.kt";
        let kotlin_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read ComprehensiveKotlinDefinitions.kt fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(&kotlin_code, Some(fixture_path)).unwrap();

        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        assert_eq!(
            result
                .definitions_of_type(&KotlinDefinitionType::Class)
                .len(),
            4
        );
        assert_eq!(
            result
                .definitions_of_type(&KotlinDefinitionType::Function)
                .len(),
            5
        );
        assert_eq!(
            result
                .definitions_of_type(&KotlinDefinitionType::Property)
                .len(),
            10
        );
        assert_eq!(
            result
                .definitions_of_type(&KotlinDefinitionType::Constructor)
                .len(),
            4
        );
        assert_eq!(
            result
                .definitions_of_type(&KotlinDefinitionType::CompanionObject)
                .len(),
            2
        );
        assert_eq!(
            result
                .definitions_of_type(&KotlinDefinitionType::Package)
                .len(),
            1
        );
        assert_eq!(
            result
                .definitions_of_type(&KotlinDefinitionType::Object)
                .len(),
            1
        );
        assert_eq!(
            result
                .definitions_of_type(&KotlinDefinitionType::EnumEntry)
                .len(),
            3
        );
    }

    #[test]
    fn test_comprehensive_definitions_fixture() {
        let analyzer = KotlinAnalyzer::new();
        let fixture_path = "src/kotlin/fixtures/ComprehensiveKotlinDefinitions.kt";
        let kotlin_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read ComprehensiveKotlinDefinitions.kt fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(&kotlin_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        println!(
            "ComprehensiveKotlinDefinitions.kt analyzer counts: {:?}",
            result.count_by_type()
        );

        validate_definition_exists(&result, "com.project.access", KotlinDefinitionType::Package);

        validate_definition_exists(&result, "Disposable", KotlinDefinitionType::Class);

        validate_definition_exists(&result, "Time", KotlinDefinitionType::Object);
        validate_definition_exists(&result, "utcClock", KotlinDefinitionType::Property);

        validate_definition_exists(&result, "Project", KotlinDefinitionType::Class);
        validate_definition_exists(&result, "absolutePath", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "name", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "default", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "display", KotlinDefinitionType::Function);

        validate_definition_exists(&result, "BASE_URL", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "urlAndPort", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "httpClient", KotlinDefinitionType::Property);

        validate_definition_exists(&result, "AccessResult", KotlinDefinitionType::Class);
        validate_definition_exists(&result, "message", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "UNKNOWN_PROJECT", KotlinDefinitionType::EnumEntry);
        validate_definition_exists(&result, "ACCESS_EXPIRED", KotlinDefinitionType::EnumEntry);
        validate_definition_exists(&result, "ACCESS_OK", KotlinDefinitionType::EnumEntry);

        validate_definition_exists(&result, "ProjectAccessService", KotlinDefinitionType::Class);
        validate_definition_exists(&result, "project", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "logger", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "clock", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "validateAccess", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "revokeAccess", KotlinDefinitionType::Function);

        validate_definition_exists_with_count(
            &result,
            "<init>",
            KotlinDefinitionType::Constructor,
            4,
        );
        validate_definition_exists_with_count(
            &result,
            "Companion",
            KotlinDefinitionType::CompanionObject,
            2,
        );

        validate_definition_exists(&result, "main", KotlinDefinitionType::Function);
    }

    #[test]
    fn test_jetbrains_extension_sample_code() {
        let analyzer = KotlinAnalyzer::new();
        let fixture_path = "src/kotlin/fixtures/JetBrainsExtensionSample.kt";
        let kotlin_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read JetBrainsExtensionSample.kt fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(&kotlin_code, Some(fixture_path)).unwrap();

        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        validate_definition_exists(
            &result,
            "com.gitlab.plugin.lsp.services",
            KotlinDefinitionType::Package,
        );
        validate_definition_exists(
            &result,
            "GitLabLanguageServerService",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &result,
            "GitLabLanguageServerExtension",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &result,
            "GitLabLanguageServerIde",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &result,
            "GitLabLanguageServerInitializationOptions",
            KotlinDefinitionType::Class,
        );

        // GitLabLanguageServerService properties
        validate_definition_exists(&result, "project", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "coroutineScope", KotlinDefinitionType::Property);
        validate_definition_exists(
            &result,
            "languageStartedPublisher",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &result,
            "languageServerBinaryUtil",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(&result, "logger", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "logExecutor", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "currentProcess", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "listenerFuture", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "serverRunning", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "lspServer", KotlinDefinitionType::Property);

        // GitLabLanguageServerService companion
        validate_definition_exists_with_count(
            &result,
            "Companion",
            KotlinDefinitionType::CompanionObject,
            1,
        );
        validate_definition_exists(
            &result,
            "LANGUAGE_SERVER_STARTED_TIMEOUT_SECONDS",
            KotlinDefinitionType::Property,
        );

        // GitLabLanguageServerService methods
        validate_definition_exists(&result, "dispose", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "startServer", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "stopServer", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "restart", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "createProcess", KotlinDefinitionType::Function);
        validate_definition_exists(
            &result,
            "resolvePluginRelativePath",
            KotlinDefinitionType::Function,
        );
        validate_definition_exists(&result, "startLogPull", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "initializeParams", KotlinDefinitionType::Function);

        validate_definition_exists(
            &result,
            "injectHttpProxyEnvironmentVariables",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn test_eclipse_extension_sample_code() {
        let analyzer = KotlinAnalyzer::new();
        let fixture_path = "src/kotlin/fixtures/EclipseExtensionSample.kt";
        let kotlin_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read EclipseExtensionSample.kt fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(&kotlin_code, Some(fixture_path)).unwrap();

        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        validate_definition_exists(
            &result,
            "com.gitlab.eclipse.lsp.plugins",
            KotlinDefinitionType::Package,
        );

        validate_definition_exists(&result, "PluginRegistry", KotlinDefinitionType::Class);

        validate_definition_exists(&result, "logger", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "registry", KotlinDefinitionType::Property);

        validate_definition_exists(&result, "get", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "register", KotlinDefinitionType::Function);
    }

    fn validate_definition_exists(
        result: &KotlinAnalyzerResult,
        name: &str,
        expected_type: KotlinDefinitionType,
    ) {
        let defs = result.definitions_by_name(name);

        assert!(!defs.is_empty(), "Should find {} definition", name);
        assert!(
            defs[0].definition_type == expected_type,
            "Definition type mismatch for {}, expected {:?}, got {:?}",
            name,
            expected_type,
            defs[0].definition_type
        );
        assert_eq!(defs.len(), 1, "Should find exactly 1 {} definition", name);
    }

    fn validate_definition_exists_with_count(
        result: &KotlinAnalyzerResult,
        name: &str,
        expected_type: KotlinDefinitionType,
        expected_count: usize,
    ) {
        let defs = result.definitions_by_name(name);

        assert!(!defs.is_empty(), "Should find {} definition", name);
        assert!(
            defs[0].definition_type == expected_type,
            "Definition type mismatch for {}, expected {:?}, got {:?}",
            name,
            expected_type,
            defs[0].definition_type
        );
        assert_eq!(
            defs.len(),
            expected_count,
            "Should find exactly {} {} definitions",
            expected_count,
            name
        );
    }
}
