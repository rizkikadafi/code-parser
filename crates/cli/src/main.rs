#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use clap::Parser;
use ignore::{DirEntry, WalkBuilder};
use parser_core::parser::{
    GenericParser, LanguageParser, ParseResult, SupportedLanguage, detect_language_from_extension,
    supported_language_from_str,
};
use parser_core::rules::{MatchWithNodes, RuleManager};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::thread;
use tracing::{error, info};

static DEFAULT_THREADS: LazyLock<usize> = LazyLock::new(num_cpus::get);

#[derive(Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct Cli {
    #[clap(subcommand)]
    command: Commands,
}

#[derive(Parser, Debug)]
enum Commands {
    Analyze {
        /// The path to the file to parse.
        #[clap(long)]
        directory: PathBuf,

        #[clap(long, default_value_t = *DEFAULT_THREADS)]
        threads: usize,

        #[clap(long, default_value = "")]
        languages: String,

        #[clap(long, default_value_t = true)]
        exclude_suggested_extensions: bool,
    },
}

// Entrypoint for the xtask CLI - A utility for performing project tasks.
// Usage: cargo run --package xtask -- <command>
// For help: cargo run --package xtask -- --help
fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt::init();

    match cli.command {
        Commands::Analyze {
            directory,
            threads,
            languages,
            exclude_suggested_extensions,
        } => {
            info!("Analyzing files in {:?}", directory);
            info!("Threads: {:?}", threads);

            let files = capture_files(&directory, &languages, exclude_suggested_extensions);
            analyze_files(&files, threads);
        }
    }

    Ok(())
}

fn file_type_ext_to_language(entry: &DirEntry) -> Option<SupportedLanguage> {
    if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
        let language = detect_language_from_extension(ext);
        if let Ok(language) = language {
            return Some(language);
        } else {
            return None;
        }
    }
    None
}

fn capture_files(
    directory: &Path,
    languages: &str,
    exclude_suggested_extensions: bool,
) -> Vec<PathBuf> {
    let mut files = Vec::new();
    // Split comma-separated languages and filter out empty strings
    let languages_set: HashSet<SupportedLanguage> = languages
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| supported_language_from_str(s).unwrap())
        .collect();

    if exclude_suggested_extensions {
        let excluded_list = languages_set
            .iter()
            .flat_map(|l| l.exclude_extensions().iter().copied())
            .collect::<Vec<&str>>();
        info!("Excluding extensions: {:?}", excluded_list);
    }

    if !languages.is_empty() {
        info!("Languages: {:?}", languages_set);
    } else {
        info!("No languages provided, will analyze all files");
    }

    let walker = WalkBuilder::new(directory)
        .require_git(false)
        // Maximum exclusions - skip everything we don't need
        .filter_entry(move |entry| {
            // For files, only include those with extensions that could be parsed
            if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                if let Some(language) = file_type_ext_to_language(&entry) {
                    if !languages_set.is_empty() {
                        return languages_set.contains(&language);
                    } else {
                        return true;
                    }
                }
            }
            true // allow directories to be traversed
        })
        .build();

    for result in walker {
        match result {
            Ok(entry) => {
                if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                    if let Some(language) = file_type_ext_to_language(&entry) {
                        if exclude_suggested_extensions
                            && language
                                .exclude_extensions()
                                .iter()
                                .any(|suffix| entry.path().ends_with(suffix))
                        {
                            continue;
                        }
                        files.push(entry.path().to_path_buf());
                    }
                }
            }
            Err(e) => {
                error!("Error walking directory: {}", e);
            }
        }
    }

    files
}

fn analyze_files(files: &[PathBuf], threads: usize) {
    if files.is_empty() {
        info!("No files found to analyze");
        return;
    }

    let analyze_time_start = std::time::Instant::now();

    let chunk_size = files.len().div_ceil(threads);
    let file_chunks: Vec<Vec<PathBuf>> = files
        .chunks(chunk_size)
        .map(|chunk| chunk.to_vec())
        .collect();

    let mut handles = vec![];
    for chunk in file_chunks.into_iter() {
        let handle = thread::spawn(move || {
            analyze_file_chunk(chunk);
        });
        handles.push(handle);
    }

    // Wait for all threads to complete
    for handle in handles {
        if let Err(e) = handle.join() {
            error!("Thread panicked: {:?}", e);
        }
    }

    let analyze_time_end = std::time::Instant::now();
    let analyze_time = analyze_time_end.duration_since(analyze_time_start);
    info!("Analyzed {} files in {:?}", files.len(), analyze_time);
}

fn analyze_file_chunk(files: Vec<PathBuf>) {
    let mut parsers: HashMap<SupportedLanguage, GenericParser> = HashMap::new();
    let analyzers = Analyzers::new();

    for file in files {
        let file_path = file.to_str().unwrap();
        let extension = file.extension().unwrap().to_str().unwrap();
        let language = detect_language_from_extension(extension).unwrap();

        parsers
            .entry(language)
            .or_insert_with(|| GenericParser::default_for_language(language));
        let parser = parsers.get(&language).unwrap();

        let file_content = std::fs::read_to_string(&file).unwrap();
        let parse_result = parser.parse(&file_content, Some(file_path)).unwrap();
        let rule_manager = RuleManager::new(language);
        let matches = rule_manager
            .execute_rules(&parse_result.ast, Some(file_path))
            .unwrap();
        analyze_file(matches, &parse_result, language, &analyzers);
    }
}

fn analyze_file(
    matches: Vec<MatchWithNodes>,
    parse_result: &ParseResult,
    supported_language: SupportedLanguage,
    analyzers: &Analyzers,
) {
    match supported_language {
        SupportedLanguage::Ruby => {
            match analyzers.ruby.analyze(&matches, parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::Python => {
            match analyzers.python.analyze(&matches, parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::Java => {
            match analyzers.java.analyze(parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::Kotlin => {
            match analyzers.kotlin.analyze(parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::CSharp => {
            match analyzers.csharp.analyze(parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::Rust => {
            match analyzers.rust.analyze(&matches, parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::TypeScript => {
            match analyzers.typescript.analyze(parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
    }
}

pub struct Analyzers {
    pub ruby: parser_core::ruby::analyzer::RubyAnalyzer,
    pub python: parser_core::python::analyzer::PythonAnalyzer,
    pub java: parser_core::java::analyzer::JavaAnalyzer,
    pub kotlin: parser_core::kotlin::analyzer::KotlinAnalyzer,
    pub csharp: parser_core::csharp::analyzer::CSharpAnalyzer,
    pub rust: parser_core::rust::analyzer::RustAnalyzer,
    pub typescript: parser_core::typescript::analyzer::TypeScriptAnalyzer,
}

impl Default for Analyzers {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzers {
    pub fn new() -> Self {
        Self {
            ruby: parser_core::ruby::analyzer::RubyAnalyzer::new(),
            python: parser_core::python::analyzer::PythonAnalyzer::new(),
            java: parser_core::java::analyzer::JavaAnalyzer::new(),
            kotlin: parser_core::kotlin::analyzer::KotlinAnalyzer::new(),
            csharp: parser_core::csharp::analyzer::CSharpAnalyzer::new(),
            rust: parser_core::rust::analyzer::RustAnalyzer::new(),
            typescript: parser_core::typescript::analyzer::TypeScriptAnalyzer::new(),
        }
    }
}
