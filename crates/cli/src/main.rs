use clap::Parser;
use ignore::WalkBuilder;
use parser_core::parser::{
    GenericParser, LanguageParser, ParseResult, SupportedLanguage, detect_language_from_extension,
};
use parser_core::rules::{MatchWithNodes, RuleManager};
use std::collections::HashMap;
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
    },
}

// Entrypoint for the xtask CLI - A utility for performing project tasks.
// Usage: cargo run --package xtask -- <command>
// For help: cargo run --package xtask -- --help
fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt::init();

    match cli.command {
        Commands::Analyze { directory, threads } => {
            analyze_files(&directory, threads);
        }
    }

    Ok(())
}

fn capture_files(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();

    let walker = WalkBuilder::new(directory)
        .require_git(false)
        // Maximum exclusions - skip everything we don't need
        .filter_entry(|entry| {
            // For files, only include those with extensions that could be parsed
            if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
                    return detect_language_from_extension(ext).is_ok();
                }
                return false;
            }
            true // allow directories to be traversed
        })
        .build();

    for result in walker {
        match result {
            Ok(entry) => {
                if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false)
                    && let Some(ext) = entry.path().extension().and_then(|e| e.to_str())
                    && detect_language_from_extension(ext).is_ok()
                {
                    files.push(entry.path().to_path_buf());
                }
            }
            Err(e) => {
                error!("Error walking directory: {}", e);
            }
        }
    }

    files
}

fn analyze_files(directory: &Path, threads: usize) {
    let files = capture_files(directory);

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
        analyze_file(matches, &parse_result, language);
    }
}

fn analyze_file(
    matches: Vec<MatchWithNodes>,
    parse_result: &ParseResult,
    supported_language: SupportedLanguage,
) {
    match supported_language {
        SupportedLanguage::Ruby => {
            let analyzer = parser_core::ruby::analyzer::RubyAnalyzer::new();
            match analyzer.analyze(&matches, &parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::Python => {
            let analyzer = parser_core::python::analyzer::PythonAnalyzer::new();
            match analyzer.analyze(&matches, &parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::Java => {
            let analyzer = parser_core::java::analyzer::JavaAnalyzer::new();
            match analyzer.analyze(&parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::Kotlin => {
            let analyzer = parser_core::kotlin::analyzer::KotlinAnalyzer::new();
            match analyzer.analyze(&parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::CSharp => {
            let analyzer = parser_core::csharp::analyzer::CSharpAnalyzer::new();
            match analyzer.analyze(&parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::Rust => {
            let analyzer = parser_core::rust::analyzer::RustAnalyzer::new();
            match analyzer.analyze(&matches, &parse_result) {
                Ok(_analysis_result) => {
                    // println!("Analysis result: {:?}", analysis_result);
                }
                Err(e) => {
                    error!("Error analyzing file: {:?}", e);
                }
            }
        }
        SupportedLanguage::TypeScript => {
            let analyzer = parser_core::typescript::analyzer::TypeScriptAnalyzer::new();
            match analyzer.analyze(&parse_result) {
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
