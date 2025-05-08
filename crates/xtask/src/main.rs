use std::fs;
use std::path::{Path, PathBuf};
extern crate anyhow;
extern crate chrono;
extern crate clap;
extern crate ignore;
extern crate reqwest;
extern crate serde;
extern crate tokio;
extern crate toml;

mod update_milestone;

use anyhow::{anyhow, Context};
use chrono::Utc;
use clap::Parser;
use ignore::WalkBuilder;
use std::sync::Mutex;
use toml::Value;
use update_milestone::{
    add_comment_to_mr, fetch_active_milestones, get_mr_current_milestone_id,
    get_numeric_id_from_gid,
};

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
    /// Fetches active milestones from GitLab, updates an MR, and comments.
    UpdateMrMilestone(UpdateMrMilestoneArgs),
}

#[derive(Parser, Debug)]
struct UpdateMrMilestoneArgs {
    /// Full path of the GitLab group (e.g., "gitlab-org").
    #[clap(long, env = "GITLAB_GROUP_FULLPATH")]
    group_full_path: String,

    /// ID or URL-encoded path of the project containing the MR.
    #[clap(long, env = "GITLAB_PROJECT_ID")]
    project_id: String,

    /// IID of the merge request to update.
    #[clap(long, env = "GITLAB_MERGE_REQUEST_IID")]
    mr_iid: String,

    /// GitLab API token (masked in output).
    #[clap(long, env = "GITLAB_TOKEN", hide_env_values = true)]
    token: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let client = reqwest::Client::new();

    match cli.command {
        Commands::CheckVersions => check_versions()?,
        Commands::UpdateMrMilestone(args) => {
            let now_iso_string = Utc::now().to_rfc3339();

            println!(
                "Running UpdateMrMilestone for group: {}, project: {}, MR IID: {}, date: {} (current runtime), token: ***MASKED***", 
                args.group_full_path, args.project_id, args.mr_iid, now_iso_string
            );

            println!(
                "Step 1: Fetching target milestone based on date: {}",
                now_iso_string
            );
            match fetch_active_milestones(
                &args.group_full_path,
                &now_iso_string,
                &args.token,
                &client,
            )
            .await?
            {
                Some(target_milestone) => {
                    println!(
                        "Step 2: Found target milestone: Title=\"{}\", GID={}, IID={}",
                        target_milestone.title, target_milestone.id, target_milestone.iid
                    );

                    println!(
                        "Step 3: Checking current milestone of MR {} in project {}",
                        args.mr_iid, args.project_id
                    );
                    let current_mr_milestone_id_opt = get_mr_current_milestone_id(
                        &args.project_id,
                        &args.mr_iid,
                        &args.token,
                        &client,
                    )
                    .await?;

                    let target_numeric_milestone_id =
                        get_numeric_id_from_gid(&target_milestone.id)?;
                    println!(
                        "Target numeric milestone ID: {}",
                        target_numeric_milestone_id
                    );

                    match current_mr_milestone_id_opt {
                        Some(current_mr_milestone_id)
                            if current_mr_milestone_id == target_numeric_milestone_id =>
                        {
                            println!(
                                "MR {} is already assigned to the target milestone {} (Title: \"{}\"). No action needed.", 
                                args.mr_iid, current_mr_milestone_id, target_milestone.title
                            );
                        }
                        _ => {
                            // This covers None (no current milestone) or Some(different_id)
                            let current_status_desc = match current_mr_milestone_id_opt {
                                Some(current_id) => {
                                    format!("Set to another milestone (Numeric ID: {})", current_id)
                                }
                                None => "Not set".to_string(),
                            };

                            let expected_milestone_desc = format!(
                                "\"{}\" (GID: {}, IID: {}, Due: {})",
                                target_milestone.title,
                                target_milestone.id,
                                target_milestone.iid,
                                target_milestone.due_date.as_deref().unwrap_or("N/A")
                            );

                            println!(
                                "MR milestone is {} (Expected: {}). Adding a comment.",
                                current_status_desc.to_lowercase(),
                                expected_milestone_desc
                            );

                            let comment_body = format!(
                                "#### Milestone Check\n\nThe milestone for this Merge Request needs attention:\n\n*   **Current Status**: {}\n*   **Expected Milestone**: {}\n\nPlease update the milestone accordingly.",
                                current_status_desc,
                                expected_milestone_desc
                            );

                            add_comment_to_mr(
                                &args.project_id,
                                &args.mr_iid,
                                &comment_body,
                                &args.token,
                                &client,
                            )
                            .await?;

                            return Err(anyhow!(
                                "MR milestone is incorrect (Current: {}, Expected: {}). A comment has been added to MR {}. Please update the milestone manually.",
                                current_status_desc.to_lowercase(), expected_milestone_desc, args.mr_iid
                            ));
                        }
                    }
                }
                None => {
                    println!(
                        "No suitable milestone found to check against for date: {}. Cannot determine if MR milestone is correct.",
                        now_iso_string
                    );
                    return Err(anyhow!(
                        "No suitable target milestone found for date: {}. MR milestone check inconclusive.",
                        now_iso_string
                    ));
                }
            }
        }
    }
    Ok(())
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

    let mismatches = Mutex::new(false);
    let errors = Mutex::new(Vec::new());

    let crates_dir = root_dir.join("crates");

    WalkBuilder::new(crates_dir).build_parallel().run(|| {
        Box::new(|entry_result| {
            match entry_result {
                Ok(entry) => {
                    if entry.file_type().is_some_and(|ft| ft.is_file())
                        && entry.file_name().to_string_lossy() == "Cargo.toml"
                    {
                        let cargo_toml_path = entry.path();
                        println!("Checking {}", cargo_toml_path.display());

                        let cargo_toml_content = match fs::read_to_string(cargo_toml_path) {
                            Ok(content) => content,
                            Err(e) => {
                                errors.lock().unwrap().push(anyhow!(e).context(format!(
                                    "Failed to read {}",
                                    cargo_toml_path.display()
                                )));
                                return ignore::WalkState::Continue;
                            }
                        };

                        let toml_value = match cargo_toml_content.parse::<Value>() {
                            Ok(value) => value,
                            Err(e) => {
                                errors.lock().unwrap().push(anyhow!(e).context(format!(
                                    "Failed to parse {}",
                                    cargo_toml_path.display()
                                )));
                                return ignore::WalkState::Continue;
                            }
                        };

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
                                        *mismatches.lock().unwrap() = true;
                                    }
                                } else {
                                    eprintln!(
                                        "Version is not a string in {}",
                                        cargo_toml_path.display()
                                    );
                                    *mismatches.lock().unwrap() = true;
                                }
                            }
                        }
                    }
                }
                Err(err) => {
                    errors
                        .lock()
                        .unwrap()
                        .push(anyhow!(err).context("Error walking directory"));
                }
            }
            ignore::WalkState::Continue
        })
    });

    let collected_errors = errors.into_inner().unwrap();
    if !collected_errors.is_empty() {
        for err in collected_errors {
            eprintln!("{:?}", err);
        }
        return Err(anyhow!("Errors occurred during version check"));
    }

    if *mismatches.lock().unwrap() {
        Err(anyhow!("Version mismatches found"))
    } else {
        println!("All Cargo.toml versions match the VERSION file.");
        Ok(())
    }
}
