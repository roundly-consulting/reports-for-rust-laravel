//! The use cases, one struct each. The manager runs them; hosts may too.

mod change_report_status;
mod create_report;
mod moderation;
mod open_moderation;
mod prune_reports;
mod reject_report;
mod resolve_report;
pub(crate) mod transition_report;

use std::sync::{Mutex, PoisonError};

use laravel::db::{self, AfterCommitError};
use laravel::time::Timestamp;

pub use change_report_status::ChangeReportStatus;
pub use create_report::CreateReport;
pub use open_moderation::OpenModeration;
pub use prune_reports::PruneReports;
pub use reject_report::RejectReport;
pub use resolve_report::ResolveReport;

use crate::error::{ReportsError, framework};

/// Runs `work` in a transaction and returns its value.
///
/// When the commit succeeded but held after-commit work failed (approvals' `ApprovalRoundOpened`,
/// a host listener on the report model), the write is stored: the failure is reported and the
/// committed value returned, so a caller never retries a write that already happened and the
/// package's own after-write events still fire.
pub(crate) async fn transaction<T>(work: impl AsyncFnOnce() -> Result<T, ReportsError>) -> Result<T, ReportsError> {
    let slot: Mutex<Option<T>> = Mutex::new(None);
    let kept = &slot;
    let outcome = db::transaction(async move |_tx| {
        let value = work().await.map_err(framework)?;
        *kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
        Ok(())
    })
    .await;
    let committed = || slot.lock().unwrap_or_else(PoisonError::into_inner).take();
    match outcome {
        Ok(()) => {
            committed().ok_or_else(|| ReportsError::Framework(laravel::Error::msg("the transaction kept no value")))
        }
        Err(error) if error.is::<AfterCommitError>() => match committed() {
            Some(value) => {
                laravel::report(error);
                Ok(value)
            }
            None => Err(ReportsError::lift(error)),
        },
        Err(error) => Err(ReportsError::lift(error)),
    }
}

/// Now, truncated to the whole second (the PHP twin's `timestamp` columns).
pub(crate) fn now() -> Timestamp {
    let now = laravel::now().timestamp();
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}
