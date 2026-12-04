//! The `reports:*` console commands, with the PHP twin's names, options and messages.

use laravel::console::{Console, command};

use crate::data::Prune;
use crate::error::ReportsError;
use crate::helper::api;

/// A whole number of days or reports: digits only (`abc`, `-5` and `2.9` are refused).
fn whole(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// Prune old, resolved/rejected/closed reports.
#[command("reports:prune")]
pub async fn prune(
    /// Prune terminal reports older than this many days (defaults to config).
    #[arg(long, allow_hyphen_values = true)]
    days: Option<String>,
    /// Permanently delete instead of soft-deleting.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let days = match days.as_deref() {
        None | Some("") => None,
        Some(value) => {
            let Some(days) = whole(value) else {
                console.error("--days must be a whole number of days (0 or more).");
                return Ok(1);
            };
            Some(days)
        }
    };
    let input = Prune { days, force };
    let count = match api().await?.prune(input).await {
        Ok(count) => count,
        Err(ReportsError::MissingPruneWindow) => {
            console.error("No --days given and reports.prune_after_days is not configured.");
            return Ok(1);
        }
        Err(error) => return Err(error.into()),
    };
    let verb = if force { "permanently deleted" } else { "soft-deleted" };
    console.line(format!("Pruned {count} report(s) ({verb})."));
    Ok(0)
}

/// Recompute and list per-subject open report counts.
#[command("reports:recount")]
pub async fn recount(
    /// Only list subjects with at least this many open reports.
    #[arg(long, allow_hyphen_values = true)]
    threshold: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let minimum = match threshold.as_deref() {
        None | Some("") => 1,
        Some(value) => {
            let Some(minimum) = whole(value) else {
                console.error("--threshold must be a whole number (0 or more).");
                return Ok(1);
            };
            minimum
        }
    };
    let rows = api().await?.open_counts(minimum).await?;
    if rows.is_empty() {
        console.line("No subjects with open reports.");
        return Ok(0);
    }
    console.table(
        ["Subject type", "Subject id", "Open reports"],
        rows.iter().map(|row| {
            [
                row.subject.kind.clone(),
                row.subject.id.to_string(),
                row.open_reports.to_string(),
            ]
        }),
    );
    Ok(0)
}
