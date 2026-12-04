use approvals_for_rust_laravel::{Reject, approvals};

use crate::data::Decision;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::events::ReportRejected;
use crate::models::Report;

use super::moderation::{decided, refused};
use super::transition_report::TransitionReport;

/// Rejects a report (the PHP `RejectReportAction`). While a moderation request is open, the
/// rejection is recorded through approvals: only a moderator the request names (or a delegate of
/// one) may make it, its rule decides when the request is rejected, and the approvals listener
/// settles the report; anyone else, a call without an actor included, is refused. Otherwise the
/// report is rejected at once, stamping the actor, the note and the time; rejecting it again is a
/// no-op that keeps the first decision.
#[derive(Debug, Clone, Copy, Default)]
pub struct RejectReport {
    transition: TransitionReport,
}

impl RejectReport {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Rejects `report`; the report as stored afterwards.
    ///
    /// # Errors
    ///
    /// [`ReportsError::ModeratorRequired`] / [`ReportsError::NotAModerator`] while moderation is
    /// open, [`ReportsError::InvalidStatusTransition`] for a report the graph can't reject.
    pub async fn execute(&self, report: &Report, decision: Decision) -> Result<Report, ReportsError> {
        if report.is_under_moderation().await? {
            let actor = decision
                .resolver
                .clone()
                .ok_or(ReportsError::ModeratorRequired { report: report.id })?;
            let mut input = Reject::new(report.model_ref(), actor.clone());
            input.reason = decision.note;
            approvals()
                .await?
                .reject(input)
                .await
                .map_err(|error| refused(report, &actor, error))?;
            return decided(report).await;
        }
        let mut report = report.clone();
        if self
            .transition
            .execute(&mut report, Status::Rejected, Some(&decision))
            .await?
            .is_some()
        {
            ReportRejected { report: report.clone() }.dispatch().await?;
        }
        Ok(report)
    }
}
