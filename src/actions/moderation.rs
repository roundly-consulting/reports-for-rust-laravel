//! What resolve and reject share while a report is under moderation.

use approvals_for_rust_laravel::ApprovalsError;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::ReportsError;
use crate::models::Report;

/// Approvals' refusal of an actor the moderation request doesn't name (nor a delegate of one),
/// as the reports error; any other error as it is.
pub(super) fn refused(report: &Report, actor: &ModelRef, error: ApprovalsError) -> ReportsError {
    match error {
        ApprovalsError::NotAuthorized(_)
        | ApprovalsError::ExcludedActor(_)
        | ApprovalsError::ExcludedPrincipal { .. }
        | ApprovalsError::NotAnApprover { .. } => ReportsError::NotAModerator {
            report: report.id,
            actor: actor.clone(),
            source: Box::new(error),
        },
        other => ReportsError::from(other),
    }
}

/// The report as stored once approvals recorded the decision (the approvals listener may have
/// settled it).
pub(super) async fn decided(report: &Report) -> Result<Report, ReportsError> {
    Report::query()
        .find(report.id)
        .await?
        .ok_or(ReportsError::MissingReport(report.id))
}
