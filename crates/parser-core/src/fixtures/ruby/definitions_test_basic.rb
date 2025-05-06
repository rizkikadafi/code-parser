
module MyModule
  class MyClass
    def initialize(name)
      @name = name
    end

    def self.class_method
      puts "Class method"
    end

    def instance_method
      puts "Instance method for #{@name}"
    end
  end

  module NestedModule
      def self.another_method; end
  end
end

def top_level_method(arg)
    puts arg
end
