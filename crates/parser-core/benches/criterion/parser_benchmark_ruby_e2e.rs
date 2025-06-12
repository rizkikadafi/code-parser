use criterion::{black_box, criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion};
use parser_core::{
    parser::{GenericParser, LanguageParser, SupportedLanguage},
    rules::{
        extract_all_env_vars, filter_matches_by_rule_id, group_matches_by_rule_id, run_rules,
        RuleManager,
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
                    let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
                    (parser, rule_manager)
                },
                |(parser, rule_manager)| {
                    // The actual workflow being benchmarked
                    let parse_result = parser.parse(black_box(code), Some("test.rb")).unwrap();
                    let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);
                },
                BatchSize::SmallInput,
            )
        });
    }
    group.finish();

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

    // Setup for rule engine benchmarks
    let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
    let complex_code = code_samples[2].1; // Use the complex code sample
    let parse_result = parser.parse(complex_code, Some("complex.rb")).unwrap();
    let rule_manager = RuleManager::new(SupportedLanguage::Ruby);

    let matches = run_rules(&parse_result.ast, Some("complex.rb"), &rule_manager);

    if !matches.is_empty() {
        c.bench_function("match_processing_pipeline", |b| {
            let rule_id = &matches[0].match_info.rule_id;
            b.iter(|| {
                let filtered = filter_matches_by_rule_id(black_box(&matches), black_box(rule_id));
                let grouped = group_matches_by_rule_id(black_box(&matches));
                let env_vars = extract_all_env_vars(black_box(
                    &matches
                        .iter()
                        .map(|m| m.match_info.clone())
                        .collect::<Vec<_>>(),
                ));
                black_box((filtered.len(), grouped.len(), env_vars.len()))
            })
        });
    }
}

criterion_group!(benches, bench_e2e);
criterion_main!(benches);
