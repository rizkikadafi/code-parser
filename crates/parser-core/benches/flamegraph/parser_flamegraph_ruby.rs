use parser_core::{
    parser::{GenericParser, LanguageParser, SupportedLanguage},
    ruby::analyzer::RubyAnalyzer,
    rules::{run_rules, RuleManager},
    DefinitionLookup,
};

fn main() {
    let complex_ruby_code = r#"
# frozen_string_literal: true

module DataProcessing
  VERSION = "2.0.0"
  CONFIG = { timeout: 60, retries: 5, max_workers: 10 }

  VALIDATOR = lambda do |input|
    input.is_a?(Hash) && input[:type].present?
  end

  TRANSFORMER = lambda { |data| data.transform_keys(&:to_sym) }

  class Processor
    attr_reader :name, :status, :worker_count
    attr_writer :config, :debug_mode
    attr_accessor :timeout, :retries, :max_memory
    attr_reader "computed_field", :created_at, :updated_at

    DEFAULT_TIMEOUT = 60
    PRIORITY_LEVELS = %w[low medium high critical urgent].freeze
    WORKER_TYPES = { fast: 2, standard: 4, heavy: 8 }.freeze

    def initialize(name, worker_count: 4)
      @name = name
      @status = :ready
      @worker_count = worker_count
      @config = {}
      @created_at = Time.current
      
      @formatter = lambda { |data| JSON.pretty_generate(data) }
      
      @error_handler = Proc.new do |error|
        puts "Error in processor: " + error.message
      end
      
      @metrics_collector = lambda do |operation, duration|
        puts "Operation completed in: " + duration.to_s + " seconds"
      end
    end

    def process(data)
      return false unless VALIDATOR.call(data)
      
      data.each_with_index do |item, index|
        next unless item.valid?
        yield item, index if block_given?
      end
      
      @status = :complete
      true
    rescue => error
      @error_handler.call(error)
      false
    end

    def handle_batch(items)
      items.map.with_index do |item, index|
        transform_item(item, index)
      end
    end

    def process_with_workers(data)
      workers = []
      
      @worker_count.times do |i|
        workers << Thread.new do
          data.select.with_index { |item, idx| idx % @worker_count == i }
              .each { |item| process_item(item) }
        end
      end
      
      workers.each(&:join)
    end

    def self.create_default
      new("default_processor")
    end

    def self.bulk_process(items)
      processor = create_default
      processor.handle_batch(items)
    end

    def self.benchmark_workers(data)
      results = {}
      
      WORKER_TYPES.each do |type, count|
        processor = new("benchmark_" + type.to_s, worker_count: count)
        start_time = Time.current
        processor.process_with_workers(data)
        results[type] = Time.current - start_time
      end
      
      results
    end

    class << self
      def configure_defaults(options = {})
        @@default_config = options
      end
      
      def reset_defaults
        @@default_config = {}
      end
      
      def supported_formats
        %w[json xml csv yaml]
      end
    end

    private

    def transform_item(item, index)
      TRANSFORMER.call(item.merge(index: index))
    end
    
    def process_item(item)
      start_time = Time.current
      result = item.process
      duration = Time.current - start_time
      @metrics_collector.call(:process_item, duration)
      result
    end
  end

  module Analytics
    METRICS_TYPES = %w[count average sum min max].freeze
    
    calculator = lambda do |data, metric_type|
      case metric_type
      when "count"
        data.length
      when "average"
        data.sum.to_f / data.length
      when "sum"
        data.sum
      when "min"
        data.min
      when "max"
        data.max
      else
        nil
      end
    end

    def self.compute_metrics(data, metrics = METRICS_TYPES)
      results = {}
      
      metrics.each do |metric|
        results[metric] = calculator.call(data, metric)
      end
      
      results
    end

    def self.generate_report(data)
      metrics = compute_metrics(data)
      
      report = {
        timestamp: Time.current,
        data_points: data.length,
        metrics: metrics
      }
      
      yield report if block_given?
      report
    end

    class MetricsCollector
      attr_reader :data_points, :start_time
      attr_accessor :collection_interval, :max_points

      COLLECTION_STRATEGIES = {
        realtime: Proc.new { |point| store_immediately(point) },
        batched: Proc.new { |point| add_to_batch(point) },
        sampled: Proc.new { |point| store_if_sample_time(point) }
      }.freeze

      def initialize(strategy: :realtime, max_points: 10000)
        @data_points = []
        @start_time = Time.current
        @max_points = max_points
        @strategy = strategy
        @collection_interval = 60
        
        @batch_processor = lambda do |batch|
          batch.each { |point| @data_points << point }
          cleanup_old_points if @data_points.length > @max_points
        end
      end

      def collect(value, metadata = {})
        point = {
          value: value,
          timestamp: Time.current,
          metadata: metadata
        }
        
        COLLECTION_STRATEGIES[@strategy].call(point)
      end

      def aggregate_by_hour
        @data_points.group_by { |point| point[:timestamp].hour }
                   .transform_values { |points| points.map { |p| p[:value] }.sum }
      end

      def self.create_with_strategy(strategy)
        new(strategy: strategy)
      end

      def self.supported_strategies
        COLLECTION_STRATEGIES.keys
      end

      class << self
        def benchmark_strategies(data)
          results = {}
          
          COLLECTION_STRATEGIES.keys.each do |strategy|
            collector = new(strategy: strategy)
            start_time = Time.current
            
            data.each { |point| collector.collect(point) }
            
            results[strategy] = Time.current - start_time
          end
          
          results
        end
      end

      private

      def cleanup_old_points
        cutoff = Time.current - (@collection_interval * 24)
        @data_points.reject! { |point| point[:timestamp] < cutoff }
      end
    end
  end

  module Workers
    MAX_WORKERS = 20
    WORKER_STATES = %i[idle running paused stopped error].freeze

    class WorkerPool
      attr_reader :workers, :queue, :state
      attr_accessor :max_workers, :timeout

      def initialize(max_workers: 5, timeout: 30)
        @workers = []
        @queue = Queue.new
        @max_workers = max_workers
        @timeout = timeout
        @state = :idle
        
        @task_processor = lambda do |task|
          puts "Processing task: " + task[:name]
          task[:block].call if task[:block]
        end
        
        @error_handler = Proc.new do |worker_id, error|
          puts "Worker error: " + error.message
        end
      end

      def start
        @state = :running
        
        @max_workers.times do |i|
          worker = Thread.new do
            loop do
              break if @state == :stopped
              
              begin
                task = @queue.pop(true)
                @task_processor.call(task)
              rescue ThreadError
                sleep 0.1
              rescue => error
                @error_handler.call(i, error)
              end
            end
          end
          
          @workers << worker
        end
      end

      def add_task(name, &block)
        @queue.push({ name: name, block: block })
      end

      def stop
        @state = :stopped
        @workers.each(&:join)
      end

      def self.create_with_defaults
        new
      end

      def self.benchmark_pool_sizes(tasks)
        results = {}
        
        [2, 4, 8, 16].each do |size|
          pool = new(max_workers: size)
          start_time = Time.current
          
          pool.start
          tasks.each { |task| pool.add_task(task[:name], &task[:block]) }
          pool.stop
          
          results[size] = Time.current - start_time
        end
        
        results
      end
    end
  end
end

class ConfigurationManager
  attr_reader :environment, :version, :loaded_at
  attr_writer :debug_mode, :log_level
  attr_accessor :max_connections, :timeout, :retry_count

  DEFAULT_SETTINGS = {
    environment: "development",
    debug_mode: true,
    log_level: "info",
    max_connections: 100,
    timeout: 30,
    retry_count: 3
  }.freeze

  ENVIRONMENT_CONFIGS = {
    development: { debug_mode: true, log_level: "debug", max_connections: 10 },
    test: { debug_mode: false, log_level: "warn", max_connections: 5 },
    production: { debug_mode: false, log_level: "error", max_connections: 200 }
  }.freeze

  CONFIG_VALIDATOR = lambda do |config|
    required_keys = %i[environment max_connections timeout]
    required_keys.all? { |key| config.key?(key) }
  end

  def initialize(env = "development")
    @environment = env
    @version = "3.0.0"
    @loaded_at = Time.current
    @settings = DEFAULT_SETTINGS.merge(ENVIRONMENT_CONFIGS[env.to_sym] || {})
    
    @change_notifier = lambda do |key, old_val, new_val|
      puts "Configuration changed: " + key.to_s + " from " + old_val.to_s + " to " + new_val.to_s
    end
    
    configure_defaults do |config|
      config[:timeout] = 60
      config[:retry_count] = 5
    end
  end

  def update_setting(key, value)
    old_value = @settings[key]
    @settings[key] = value
    @change_notifier.call(key, old_value, value)
  end

  def configure_defaults(&block)
    config = {}
    block.call(config) if block_given?
    @settings.merge!(config)
  end

  def validate_configuration
    unless CONFIG_VALIDATOR.call(@settings)
      raise ArgumentError, "Invalid configuration"
    end
  end

  def self.load_from_env(env)
    new(env)
  end

  def self.create_for_testing
    config = new("test")
    config.update_setting(:debug_mode, true)
    config
  end

  class << self
    def supported_environments
      ENVIRONMENT_CONFIGS.keys
    end
    
    def validate_environment(env)
      ENVIRONMENT_CONFIGS.key?(env.to_sym)
    end
  end
end

# Additional authentication service patterns
module AuthenticationService
  class CredentialsChecker
    attr_reader :user, :attempts
    attr_accessor :max_attempts, :lockout_duration

    ENCRYPTION_METHODS = %w[bcrypt scrypt argon2].freeze
    
    def initialize(user, password)
      @user = user
      @password = password
      @attempts = 0
      @max_attempts = 3
      @lockout_duration = 300
      
      @hasher = lambda do |password, salt|
        Digest::SHA256.hexdigest(password + salt)
      end
      
      @validator = Proc.new do |input_password, stored_hash, salt|
        computed_hash = @hasher.call(input_password, salt)
        computed_hash == stored_hash
      end
    end

    def valid_password?
      return false if locked_out?
      
      @attempts += 1
      
      is_valid = @validator.call(@password, @user.password_hash, @user.salt)
      
      if is_valid
        reset_attempts
      else
        lock_user if @attempts >= @max_attempts
      end
      
      is_valid
    end

    def self.authenticate(email, password)
      user = User.find_by_email(email)
      return nil unless user

      checker = new(user, password)
      checker.valid_password? ? user : nil
    end

    def self.supported_encryption_methods
      ENCRYPTION_METHODS
    end

    class << self
      def benchmark_encryption_methods(password, iterations = 1000)
        results = {}
        
        ENCRYPTION_METHODS.each do |method|
          start_time = Time.current
          
          iterations.times do
            case method
            when "bcrypt"
              BCrypt::Password.create(password)
            when "scrypt"
              SCrypt::Password.create(password)
            when "argon2"
              Argon2::Password.create(password)
            end
          end
          
          results[method] = Time.current - start_time
        end
        
        results
      end
    end

    private

    def locked_out?
      @user.locked_until && @user.locked_until > Time.current
    end

    def reset_attempts
      @attempts = 0
      @user.update(locked_until: nil, failed_attempts: 0)
    end

    def lock_user
      @user.update(locked_until: Time.current + @lockout_duration)
    end
  end
end

# Global configuration handlers
config_loader = Proc.new do |file_path|
  if File.exist?(file_path)
    YAML.load_file(file_path)
  else
    {}
  end
end

performance_tracker = lambda do |operation|
  start_time = Time.current
  yield if block_given?
  duration = Time.current - start_time
  puts "Operation completed in: " + duration.to_s + " seconds"
end
"#;

    // This exercises all components: Rules -> FQN -> Definition Extraction -> Analysis
    let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
    let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
    let analyzer = RubyAnalyzer::new();

    let parse_result = parser
        .parse(complex_ruby_code, Some("complex_ruby_benchmark.rb"))
        .unwrap();

    println!("Starting Ruby definition extraction flamegraph benchmark...");
    println!("Code size: {} characters", complex_ruby_code.len());
    println!("Running 1000 iterations of the full definition extraction pipeline...");

    let matches = run_rules(
        &parse_result.ast,
        Some("complex_ruby_benchmark.rb"),
        &rule_manager,
    );

    let analysis_result = analyzer.analyze(&matches, &parse_result).unwrap();

    let _definition_count = analysis_result.definitions.len();
    let _counts_by_type = analysis_result.count_definitions_by_type();
    let _definitions_with_fqn = analysis_result.definitions_with_fqn();
    let _fqn_strings = analysis_result.ruby_definition_fqn_strings();
    let _definition_names = analysis_result.definition_names();

    println!(
        "Completed - Found {} definitions, {} with FQN",
        analysis_result.definitions.len(),
        analysis_result.definitions_with_fqn().len()
    );

    println!("Flamegraph benchmark completed!");
    println!("This profile should show hotspots in:");
    println!("  - Rule pattern matching");
    println!("  - FQN computation and AST traversal");
    println!("  - Definition extraction and classification");
    println!("  - Metadata computation and aggregation");
}
