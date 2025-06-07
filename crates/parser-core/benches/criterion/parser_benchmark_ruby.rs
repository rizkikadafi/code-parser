use criterion::{black_box, criterion_group, criterion_main, Criterion};
use parser_core::{
    parser::{GenericParser, LanguageParser, SupportedLanguage},
    ruby::ruby_ast::RULES_CONFIG,
    rules::{
        extract_all_env_vars, filter_matches_by_rule_id, group_matches_by_rule_id, run_rules,
        RuleEngine, RuleManager,
    },
};

fn bench_ruby_parsing(c: &mut Criterion) {
    let simple_ruby = r#"
class Calculator
  def add(a, b)
    a + b
  end
end
"#;

    let complex_ruby = r#"
module MathUtils
  class Calculator
    attr_accessor :value

    def initialize(initial = 0)
      @value = initial
    end

    def add(number)
      @value += number
      self
    end

    def subtract(number)
      @value -= number
      self
    end

    def multiply(number)
      @value *= number
      self
    end

    def divide(number)
      raise ArgumentError, "Cannot divide by zero" if number.zero?
      @value /= number
      self
    end

    def result
      @value
    end

    def reset
      @value = 0
      self
    end
  end

  def self.factorial(n)
    return 1 if n <= 1
    n * factorial(n - 1)
  end
end

calc = MathUtils::Calculator.new(10)
result = calc.add(5).multiply(2).subtract(3).result
factorial_5 = MathUtils.factorial(5)
"#;

    let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);

    c.bench_function("parse_simple_ruby", |b| {
        b.iter(|| {
            parser
                .parse(black_box(simple_ruby), Some("simple.rb"))
                .unwrap()
        })
    });

    c.bench_function("parse_complex_ruby", |b| {
        b.iter(|| {
            parser
                .parse(black_box(complex_ruby), Some("complex.rb"))
                .unwrap()
        })
    });

    c.bench_function("parser_creation", |b| {
        b.iter(|| GenericParser::default_for_language(black_box(SupportedLanguage::Ruby)))
    });

    // Rule Engine Benchmarks
    c.bench_function("rule_engine_creation", |b| b.iter(|| RuleEngine::new(&[])));

    c.bench_function("rule_lazy_static_access", |b| {
        b.iter(|| {
            let _rules = &*RULES_CONFIG;
            black_box(_rules.len())
        })
    });

    // Setup for rule execution benchmarks
    let parse_result = parser.parse(complex_ruby, Some("complex.rb")).unwrap();
    let mut rule_manager = RuleManager::new();
    rule_manager
        .load_language_rules(SupportedLanguage::Ruby)
        .unwrap();
    let lang_rules = rule_manager
        .get_language_rules(SupportedLanguage::Ruby)
        .unwrap();
    let all_rules = lang_rules.all_rules();

    c.bench_function("rule_engine_execute", |b| {
        let engine = RuleEngine::new(&all_rules);
        b.iter(|| {
            engine
                .execute_rules(black_box(&parse_result.ast), Some("complex.rb"))
                .unwrap()
        })
    });

    c.bench_function("run_rules_convenience", |b| {
        let engine = RuleEngine::new(&all_rules);
        b.iter(|| run_rules(black_box(&parse_result.ast), Some("complex.rb"), &engine))
    });

    // Generate some matches for filtering/grouping benchmarks
    let engine = RuleEngine::new(&all_rules);
    let matches = run_rules(&parse_result.ast, Some("complex.rb"), &engine);

    if !matches.is_empty() {
        c.bench_function("filter_matches_by_rule_id", |b| {
            let rule_id = &matches[0].rule_id;
            b.iter(|| filter_matches_by_rule_id(black_box(&matches), black_box(rule_id)))
        });

        c.bench_function("group_matches_by_rule_id", |b| {
            b.iter(|| group_matches_by_rule_id(black_box(&matches)))
        });

        c.bench_function("extract_all_env_vars", |b| {
            b.iter(|| extract_all_env_vars(black_box(&matches)))
        });
    }
}

criterion_group!(benches, bench_ruby_parsing);
criterion_main!(benches);
