use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context};
use clap::Parser;
use toml::Value;
use walkdir::WalkDir;

/// A utility for performing repository tasks.
#[derive(Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct Cli {
    #[clap(subcommand)]
    command: Commands,
}

#[derive(Parser, Debug)]
enum Commands {
    /// Checks that all Cargo.toml versions match the VERSION file.
    CheckVersions,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::CheckVersions => check_versions(),
    }
}

fn check_versions() -> anyhow::Result<()> {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let root_dir = manifest_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| anyhow!("Failed to find workspace root"))?;

    let version_file_path = root_dir.join("VERSION");
    let expected_version = fs::read_to_string(&version_file_path)
        .with_context(|| {
            format!(
                "Failed to read version from {}",
                version_file_path.display()
            )
        })?
        .trim()
        .to_string();

    println!("Expected version: {}", expected_version);

    let mut mismatches = false;

    let crates_dir = root_dir.join("crates");

    for entry in WalkDir::new(crates_dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy() == "Cargo.toml")
    {
        let cargo_toml_path = entry.path();

        println!("Checking {}", cargo_toml_path.display());

        let cargo_toml_content = fs::read_to_string(cargo_toml_path)
            .with_context(|| format!("Failed to read {}", cargo_toml_path.display()))?;

        let toml_value = cargo_toml_content
            .parse::<Value>()
            .with_context(|| format!("Failed to parse {}", cargo_toml_path.display()))?;

        if let Some(package) = toml_value.get("package") {
            if let Some(version_value) = package.get("version") {
                if let Some(version_str) = version_value.as_str() {
                    if version_str != expected_version {
                        eprintln!(
                            "Version mismatch in {}: expected {}, found {}",
                            cargo_toml_path.display(),
                            expected_version,
                            version_str
                        );
                        mismatches = true;
                    }
                } else {
                    eprintln!("Version is not a string in {}", cargo_toml_path.display());
                    mismatches = true;
                }
            } // If no package.version, it might be a workspace root Cargo.toml or similar.
        } else if cargo_toml_path.ends_with("Cargo.toml")
            && cargo_toml_path
                .strip_prefix(root_dir)
                .is_ok_and(|p| p.components().count() <= 1)
        {
            println!(
                "Skipping potential workspace root Cargo.toml: {}",
                cargo_toml_path.display()
            );
        }
    }

    if mismatches {
        Err(anyhow!("Version mismatches found"))
    } else {
        println!("All Cargo.toml versions match the VERSION file.");
        Ok(())
    }
}
