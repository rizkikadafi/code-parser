use anyhow::{anyhow, Context};
use chrono::{DateTime, NaiveDate, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Milestone {
    pub title: String,
    pub id: String,
    pub iid: String,
    pub due_date: Option<String>,
    pub expired: bool,
}

#[derive(Deserialize, Debug)]
struct MilestoneConnection {
    nodes: Option<Vec<Milestone>>,
}

#[derive(Deserialize, Debug)]
struct GroupData {
    milestones: Option<MilestoneConnection>,
}

#[derive(Deserialize, Debug)]
struct DataWrapper {
    group: Option<GroupData>,
}

#[derive(Deserialize, Debug)]
struct GraphQLResponse {
    data: Option<DataWrapper>,
}

#[derive(Serialize)]
struct GraphQLVariables<'a> {
    #[serde(rename = "fullPath")]
    full_path: &'a str,
}

#[derive(Serialize)]
struct GraphQLPayload<'a> {
    query: &'a str,
    variables: GraphQLVariables<'a>,
}

#[derive(Serialize)]
struct UpdateMRPayload {
    milestone_id: u64,
}

#[derive(Serialize)]
struct NotePayload<'a> {
    body: &'a str,
}

pub fn get_numeric_id_from_gid(gid: &str) -> anyhow::Result<u64> {
    let parts: Vec<&str> = gid.split('/').collect();
    if parts.len() < 2 {
        return Err(anyhow!("Invalid GID format: {}", gid));
    }
    parts
        .last()
        .ok_or_else(|| anyhow!("GID splitting failed for: {}", gid))?
        .parse::<u64>()
        .with_context(|| format!("Failed to parse numeric ID from GID part in: {}", gid))
}

#[derive(Deserialize, Debug)]
struct MRMilestoneDetails {
    id: u64,
}

#[derive(Deserialize, Debug)]
struct MRDetailsResponse {
    milestone: Option<MRMilestoneDetails>,
}

pub async fn get_mr_current_milestone_id(
    project_id: &str,
    mr_iid: &str,
    token: &str,
    client: &Client,
) -> anyhow::Result<Option<u64>> {
    let mr_url = format!(
        "https://gitlab.com/api/v4/projects/{}/merge_requests/{}",
        project_id, mr_iid
    );
    println!("Fetching current MR details from: {}", mr_url);

    let response = client
        .get(&mr_url)
        .header("PRIVATE-TOKEN", token)
        .send()
        .await
        .with_context(|| format!("Failed to send request to fetch MR details from {}", mr_url))?;

    if response.status().is_success() {
        let mr_details: MRDetailsResponse = response.json().await.with_context(|| {
            format!(
                "Failed to parse JSON response for MR details from {}",
                mr_url
            )
        })?;

        if let Some(milestone_details) = mr_details.milestone {
            println!("Current MR milestone ID: {}", milestone_details.id);
            Ok(Some(milestone_details.id))
        } else {
            println!("MR is not currently assigned to any milestone.");
            Ok(None)
        }
    } else {
        let status = response.status();
        let error_text = response
            .text()
            .await
            .unwrap_or_else(|_| "Failed to read error text from MR details response".to_string());
        Err(anyhow!(
            "Failed to fetch MR details. Status: {}. URL: {}. Details: {}",
            status,
            mr_url,
            error_text
        ))
    }
}

pub async fn fetch_active_milestones(
    group_full_path: &str,
    today_iso_string: &str,
    token: &str,
    client: &Client,
) -> anyhow::Result<Option<Milestone>> {
    println!("Parsing 'today' date: {}", today_iso_string);
    let today_datetime = DateTime::parse_from_rfc3339(today_iso_string)
        .with_context(|| format!("Failed to parse 'today_iso_string': {}", today_iso_string))?
        .with_timezone(&Utc);
    let today_date_naive = today_datetime.date_naive();
    println!("Successfully parsed 'today' to: {}", today_date_naive);

    println!(
        "Fetching active group milestones using GraphQL for group: {} (token: ***MASKED***)",
        group_full_path
    );

    let graphql_query = r#"
      query GetGroupMilestones($fullPath: ID!) {
        group(fullPath: $fullPath) {
          milestones(state: active) {
             nodes {
              title
              id
              iid
              createdAt
              dueDate
              expired
            }
          }
        }
      }
  "#;

    let payload = GraphQLPayload {
        query: graphql_query,
        variables: GraphQLVariables {
            full_path: group_full_path,
        },
    };

    let response = client
        .post("https://gitlab.com/api/graphql")
        .header("Authorization", format!("Bearer {}", token))
        .json(&payload)
        .send()
        .await
        .context("Failed to send request to GitLab GraphQL API")?;

    if !response.status().is_success() {
        let status = response.status();
        let error_text = response.text().await.unwrap_or_else(|_| {
            "Failed to read error text from GraphQL API error response".to_string()
        });
        eprintln!(
            "GitLab GraphQL API request failed: {} - {}",
            status, error_text
        );
        return Err(anyhow!(
            "GitLab GraphQL API request failed with status: {}. Details: {}",
            status,
            error_text
        ));
    }

    let gql_response: GraphQLResponse = response
        .json()
        .await
        .context("Failed to parse JSON response from GitLab GraphQL API")?;

    let data = if let Some(d) = gql_response.data {
        d
    } else {
        println!(
            "No 'data' field in GraphQL response. Response: {:?}",
            gql_response
        );
        return Ok(None);
    };

    let group_data = if let Some(g) = data.group {
        g
    } else {
        println!(
            "No 'group' field in GraphQL data for group '{}'. Check if group path is correct.",
            group_full_path
        );
        return Ok(None);
    };

    let milestones_conn = if let Some(mc) = group_data.milestones {
        mc
    } else {
        println!(
            "No 'milestones' field in group data for group '{}'.",
            group_full_path
        );
        return Ok(None);
    };

    let milestones_nodes = if let Some(mn) = milestones_conn.nodes {
        mn
    } else {
        println!(
            "No 'nodes' field in milestones connection for group '{}'.",
            group_full_path
        );
        return Ok(None);
    };

    if milestones_nodes.is_empty() {
        println!(
            "No active milestones found for group '{}'.",
            group_full_path
        );
        return Ok(None);
    }

    let mut candidate_milestones: Vec<Milestone> = Vec::new();
    for milestone in milestones_nodes {
        if !milestone.expired {
            if let Some(due_date_str) = &milestone.due_date {
                println!(
                    "Milestone: {} has due date: {}",
                    milestone.title, due_date_str
                );
                match NaiveDate::parse_from_str(due_date_str, "%Y-%m-%d") {
                    Ok(parsed_due_date) => {
                        if parsed_due_date >= today_date_naive {
                            candidate_milestones.push(milestone.clone());
                        }
                    }
                    Err(_e) => {
                        println!(
                            "Warning: Could not parse due_date '{}' for non-expired milestone '{}'",
                            due_date_str, milestone.title
                        );
                    }
                }
            } else {
                println!(
                    "Warning: Non-expired milestone '{}' has no due_date",
                    milestone.title
                );
            }
        }
    }

    if candidate_milestones.is_empty() {
        println!(
            "No non-expired milestones found for group '{}' with due date on or after {}.",
            group_full_path, today_date_naive
        );
        return Ok(None);
    }

    let earliest_milestone_opt = candidate_milestones
        .into_iter()
        .filter_map(|m| {
            m.due_date
                .as_ref()
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                .map(|parsed_date| (m, parsed_date))
        })
        .min_by_key(|(_, parsed_date)| *parsed_date);

    if let Some((earliest_milestone, _)) = earliest_milestone_opt {
        println!("Selected current milestone (earliest on/after today): Title: \"{}\", Due: {:?}, Expired: {}", 
            earliest_milestone.title, earliest_milestone.due_date, earliest_milestone.expired);
        Ok(Some(earliest_milestone))
    } else {
        println!("Could not determine earliest milestone from non-expired candidates for group '{}'. This might happen if all candidates had unparseable due dates.", group_full_path);
        Ok(None)
    }
}

pub async fn update_mr_details(
    project_id: &str,
    mr_iid: &str,
    target_milestone: &Milestone,
    token: &str,
    client: &Client,
) -> anyhow::Result<()> {
    println!(
        "Attempting to update MR {} in project {} with milestone \"{}\" (IID: {}, GID: {})",
        mr_iid, project_id, target_milestone.title, target_milestone.iid, target_milestone.id
    );

    let numeric_milestone_id = get_numeric_id_from_gid(&target_milestone.id)?;
    println!("Numeric milestone ID for update: {}", numeric_milestone_id);

    // 1. Update MR with new milestone
    let update_url = format!(
        "https://gitlab.com/api/v4/projects/{}/merge_requests/{}",
        project_id, mr_iid
    );
    let update_payload = UpdateMRPayload {
        milestone_id: numeric_milestone_id,
    };

    let update_resp = client
        .put(&update_url)
        .header("PRIVATE-TOKEN", token) // Standard for GitLab REST
        .json(&update_payload)
        .send()
        .await
        .context(format!(
            "Failed to send MR update request to {}",
            update_url
        ))?;

    if update_resp.status().is_success() {
        println!(
            "Successfully updated MR {} with milestone ID {}.",
            mr_iid, numeric_milestone_id
        );
    } else {
        let status = update_resp.status();
        let error_text = update_resp
            .text()
            .await
            .unwrap_or_else(|_| "Failed to read error text from MR update response".to_string());
        return Err(anyhow!(
            "Failed to update MR milestone. Status: {}. URL: {}. Details: {}",
            status,
            update_url,
            error_text
        ));
    }

    // 2. Add comment to MR
    let note_url = format!(
        "https://gitlab.com/api/v4/projects/{}/merge_requests/{}/notes",
        project_id, mr_iid
    );
    let comment_body = format!(
        "Milestone updated to: **{}** (IID: {}, Due: {})",
        target_milestone.title,
        target_milestone.iid,
        target_milestone.due_date.as_deref().unwrap_or("N/A")
    );
    let note_payload = NotePayload {
        body: &comment_body,
    };

    let note_resp = client
        .post(&note_url)
        .header("PRIVATE-TOKEN", token)
        .json(&note_payload)
        .send()
        .await
        .context(format!("Failed to send MR note request to {}", note_url))?;

    if note_resp.status().is_success() {
        println!(
            "Successfully added comment to MR {}: '{}'",
            mr_iid, comment_body
        );
    } else {
        let status = note_resp.status();
        let error_text = note_resp
            .text()
            .await
            .unwrap_or_else(|_| "Failed to read error text from MR note response".to_string());
        eprintln!(
            "Failed to add comment to MR. Status: {}. URL: {}. Details: {}",
            status, note_url, error_text
        );
    }

    Ok(())
}

pub async fn add_comment_to_mr(
    project_id: &str,
    mr_iid: &str,
    comment_body: &str,
    token: &str,
    client: &Client,
) -> anyhow::Result<()> {
    let note_url = format!(
        "https://gitlab.com/api/v4/projects/{}/merge_requests/{}/notes",
        project_id, mr_iid
    );
    let note_payload = NotePayload { body: comment_body };

    let note_resp = client
        .post(&note_url)
        .header("PRIVATE-TOKEN", token)
        .json(&note_payload)
        .send()
        .await
        .context(format!("Failed to send MR note request to {}", note_url))?;

    if note_resp.status().is_success() {
        println!(
            "Successfully added comment to MR {}: '{}'",
            mr_iid, comment_body
        );
        Ok(())
    } else {
        let status = note_resp.status();
        let error_text = note_resp
            .text()
            .await
            .unwrap_or_else(|_| "Failed to read error text from MR note response".to_string());
        Err(anyhow!(
            "Failed to add comment to MR. Status: {}. URL: {}. Details: {}",
            status,
            note_url,
            error_text
        ))
    }
}
