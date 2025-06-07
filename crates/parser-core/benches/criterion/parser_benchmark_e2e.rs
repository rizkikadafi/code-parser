use criterion::{black_box, criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion};
use parser_core::{
    parser::{
        detect_language_from_path, parse_with_auto_detection, GenericParser, LanguageParser,
        SupportedLanguage,
    },
    ruby::ruby_ast::RULES_CONFIG,
    rules::{
        extract_all_env_vars, filter_matches_by_rule_id, group_matches_by_rule_id, run_rules,
        RuleEngine, RuleManager,
    },
};

fn bench_e2e(c: &mut Criterion) {
    // Different complexity levels of Ruby code
    let code_samples = vec![
        (
            "simple",
            r#"
class Hello
  def greet
    puts "Hello"
  end
end
"#,
        ),
        (
            "medium",
            r#"
module UserManagement
  class User
    attr_accessor :name, :email, :role
    
    def initialize(name, email, role = :user)
      @name = name
      @email = email
      @role = role
    end
    
    def admin?
      @role == :admin
    end
    
    def self.find_by_email(email)
      # Implementation here
    end
  end
end
"#,
        ),
        (
            "complex",
            r#"
module ApplicationCore
  class BaseController
    include AuthenticationHelpers
    include ValidationHelpers
    
    attr_reader :request, :response, :session
    
    def initialize(request, response, session = {})
      @request = request
      @response = response
      @session = session
    end
    
    def process_action(action_name)
      before_action
      send(action_name) if respond_to?(action_name)
      after_action
    rescue => e
      handle_error(e)
    end
    
    private
    
    def before_action
      authenticate_user!
      validate_csrf_token
    end
    
    def after_action
      log_action
      cleanup_resources
    end
    
    def handle_error(error)
      logger.error(error.message)
      render_error_page(error)
    end
    
    class << self
      def inherited(subclass)
        subclass.extend(ClassMethods)
      end
      
      def before_filter(method_name, options = {})
        @before_filters ||= []
        @before_filters << { method: method_name, options: options }
      end
    end
    
    module ClassMethods
      def resource_name
        name.demodulize.underscore
      end
    end
  end
end
"#,
        ),
    ];

    // Benchmark end-to-end workflow with different code complexities
    let mut group = c.benchmark_group("end_to_end_workflow");
    for (name, code) in &code_samples {
        group.bench_with_input(BenchmarkId::new("full_workflow", name), code, |b, code| {
            b.iter_batched(
                || {
                    // Setup: create fresh instances for each iteration
                    let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
                    let mut rule_manager = RuleManager::new();
                    rule_manager
                        .load_language_rules(SupportedLanguage::Ruby)
                        .unwrap();
                    (parser, rule_manager)
                },
                |(parser, rule_manager)| {
                    // The actual workflow being benchmarked
                    let lang = detect_language_from_path("test.rb").unwrap();
                    let parse_result = parser.parse(black_box(code), Some("test.rb")).unwrap();
                    let lang_rules = rule_manager.get_language_rules(lang).unwrap();
                    let all_rules = lang_rules.all_rules();
                    let engine = RuleEngine::new(&all_rules);
                    let _matches = run_rules(&parse_result.ast, Some("test.rb"), &engine);
                },
                BatchSize::SmallInput,
            )
        });
    }
    group.finish();

    // Benchmark auto-detection workflow
    let mut auto_group = c.benchmark_group("auto_detection_workflow");
    for (name, code) in &code_samples {
        auto_group.bench_with_input(BenchmarkId::new("auto_parse", name), code, |b, code| {
            b.iter(|| {
                let _result = parse_with_auto_detection(black_box(code), "test.rb").unwrap();
            })
        });
    }
    auto_group.finish();

    // Benchmark multi-language detection
    c.bench_function("multi_language_detection", |b| {
        let files = [
            "app.rb",
            "script.py",
            "main.js",
            "index.ts",
            "main.go",
            "lib.rs",
            "controller.rb",
            "model.py",
            "component.jsx",
            "service.ts",
            "handler.go",
            "mod.rs",
        ];
        b.iter(|| {
            for file in &files {
                black_box(detect_language_from_path(black_box(file)).unwrap());
            }
        })
    });

    // Benchmark rule manager operations
    c.bench_function("rule_manager_full_cycle", |b| {
        b.iter(|| {
            let mut manager = RuleManager::new();
            manager
                .load_language_rules(SupportedLanguage::Ruby)
                .unwrap();
            let _stats = manager.stats();
            let _supported = manager.supported_languages();
            let _has_rules = manager.has_language_rules(SupportedLanguage::Ruby);
        })
    });

    // Memory pressure test - parsing multiple files
    c.bench_function("memory_pressure_parsing", |b| {
        let files_and_code: Vec<(String, &str)> = code_samples
            .iter()
            .enumerate()
            .flat_map(|(i, (_, code))| {
                (0..10).map(move |j| (format!("file_{}_{}.rb", i, j), *code))
            })
            .collect();

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);

        b.iter(|| {
            let results: Vec<_> = files_and_code
                .iter()
                .map(|(filename, code)| parser.parse(black_box(code), Some(filename)).unwrap())
                .collect();
            black_box(results.len())
        })
    });

    // Rule Engine specific benchmarks
    let mut rule_engine_group = c.benchmark_group("rule_engine_operations");

    // Setup for rule engine benchmarks
    let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
    let complex_code = code_samples[2].1; // Use the complex code sample
    let parse_result = parser.parse(complex_code, Some("complex.rb")).unwrap();
    let mut rule_manager = RuleManager::new();
    rule_manager
        .load_language_rules(SupportedLanguage::Ruby)
        .unwrap();
    let lang_rules = rule_manager
        .get_language_rules(SupportedLanguage::Ruby)
        .unwrap();
    let all_rules = lang_rules.all_rules();

    rule_engine_group.bench_function("rule_engine_vs_convenience", |b| {
        let engine = RuleEngine::new(&all_rules);
        b.iter(|| {
            // Compare direct engine usage vs convenience function
            let engine_matches = engine
                .execute_rules(black_box(&parse_result.ast), Some("complex.rb"))
                .unwrap();

            let convenience_matches =
                run_rules(black_box(&parse_result.ast), Some("complex.rb"), &engine);

            black_box((engine_matches.len(), convenience_matches.len()))
        })
    });

    // Benchmark match processing operations
    let engine = RuleEngine::new(&all_rules);
    let matches = run_rules(&parse_result.ast, Some("complex.rb"), &engine);

    if !matches.is_empty() {
        rule_engine_group.bench_function("match_processing_pipeline", |b| {
            let rule_id = &matches[0].rule_id;
            b.iter(|| {
                let filtered = filter_matches_by_rule_id(black_box(&matches), black_box(rule_id));
                let grouped = group_matches_by_rule_id(black_box(&matches));
                let env_vars = extract_all_env_vars(black_box(&matches));
                black_box((filtered.len(), grouped.len(), env_vars.len()))
            })
        });

        rule_engine_group.bench_function("lazy_static_vs_manager", |b| {
            b.iter(|| {
                // Compare lazy static access vs rule manager
                let lazy_rules = &*RULES_CONFIG;
                let manager_rules = lang_rules.all_rules();
                black_box((lazy_rules.len(), manager_rules.len()))
            })
        });
    }

    rule_engine_group.finish();
}

criterion_group!(benches, bench_e2e);
criterion_main!(benches);
