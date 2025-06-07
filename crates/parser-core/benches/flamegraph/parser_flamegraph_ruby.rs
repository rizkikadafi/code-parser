use parser_core::{
    parser::{GenericParser, LanguageParser, SupportedLanguage},
    rules::{
        extract_all_env_vars, filter_matches_by_rule_id, group_matches_by_rule_id, run_rules,
        RuleEngine, RuleManager,
    },
};

fn main() {
    let complex_ruby_code = r#"
module DataProcessing
  class DataAnalyzer
    include Enumerable
    
    attr_accessor :data, :filters
    
    def initialize(data)
      @data = data
      @filters = []
    end
    
    def add_filter(&block)
      @filters << block
      self
    end
    
    def process
      filtered_data = apply_filters(@data)
      analyze_data(filtered_data)
    end
    
    def each(&block)
      @data.each(&block)
    end
    
    class << self
      def from_csv(file_path)
        data = CSV.read(file_path, headers: true)
        new(data)
      end
      
      def supported_formats
        %w[csv json xml]
      end
    end
    
    private
    
    def apply_filters(data)
      @filters.reduce(data) do |filtered, filter|
        filtered.select(&filter)
      end
    end
    
    def analyze_data(data)
      {
        count: data.length,
        unique_values: data.uniq.length,
        statistics: calculate_statistics(data)
      }
    end
    
    def calculate_statistics(data)
      numeric_data = data.select { |item| item.is_a?(Numeric) }
      return {} if numeric_data.empty?
      
      {
        mean: numeric_data.sum.to_f / numeric_data.length,
        min: numeric_data.min,
        max: numeric_data.max
      }
    end
  end
  
  module Validators
    def self.validate_format(format)
      DataAnalyzer.supported_formats.include?(format.to_s)
    end
    
    def self.validate_data(data)
      !data.nil? && data.respond_to?(:each)
    end
  end
end

# Usage example
analyzer = DataProcessing::DataAnalyzer.new([1, 2, 3, 4, 5])
analyzer.add_filter { |x| x > 2 }
result = analyzer.process
"#;

    let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
    let mut rule_manager = RuleManager::new();
    rule_manager
        .load_language_rules(SupportedLanguage::Ruby)
        .unwrap();
    let lang_rules = rule_manager
        .get_language_rules(SupportedLanguage::Ruby)
        .unwrap();
    let all_rules = lang_rules.all_rules();

    let engine = RuleEngine::new(&all_rules);

    let parse_result = parser
        .parse(complex_ruby_code, Some("analyzer.rb"))
        .unwrap();
    let matches = run_rules(&parse_result.ast, Some("analyzer.rb"), &engine);

    if !matches.is_empty() {
        let rule_id = &matches[0].rule_id;

        for _ in 0..2_000 {
            let _filtered = filter_matches_by_rule_id(&matches, rule_id);
            let _grouped = group_matches_by_rule_id(&matches);
            let _env_vars = extract_all_env_vars(&matches);
        }
    }
}
