//! The use cases, one struct each. The manager runs them; hosts may too.

mod change_report_status;
mod create_report;
mod moderation;
mod open_moderation;
mod prune_reports;
mod reject_report;
mod resolve_report;
pub(crate) mod transition_report;

use laravel::db;
use laravel::time::Timestamp;

pub use change_report_status::ChangeReportStatus;
pub use create_report::CreateReport;
pub use open_moderation::OpenModeration;
pub use prune_reports::PruneReports;
pub use reject_report::RejectReport;
pub use resolve_report::ResolveReport;

use crate::error::{ReportsError, framework};

/// Runs `work` in a transaction.
pub(crate) async fn transaction<T>(work: impl AsyncFnOnce() -> Result<T, ReportsError>) -> Result<T, ReportsError> {
    db::transaction(async move |_tx| work().await.map_err(framework))
        .await
        .map_err(ReportsError::lift)
}

/// Now, truncated to the whole second (the PHP twin's `timestamp` columns).
pub(crate) fn now() -> Timestamp {
    let now = laravel::now().timestamp();
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}
