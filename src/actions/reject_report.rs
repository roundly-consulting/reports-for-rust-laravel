use approvals_for_rust_laravel::{Reject, approvals};

use crate::data::Decision;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::events::ReportRejected;
use crate::models::Report;

use super::moderation::{decided, refused};
use super::transition_report::{Transition, TransitionReport};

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
        // Checked under the report's row lock: a moderation request opened after the caller
        // looked still routes the decision to the moderators.
        let mut moved = report.clone();
        match self
            .transition
            .execute_unless_moderated(&mut moved, Status::Rejected, Some(&decision))
            .await?
        {
            Transition::UnderModeration => through_moderation(report, decision).await,
            Transition::Ran(from) => {
                if from.is_some() {
                    ReportRejected { report: moved.clone() }.dispatch().await?;
                }
                Ok(moved)
            }
        }
    }
}

/// Records the decision on the open moderation request; approvals refuses anyone it doesn't name.
async fn through_moderation(report: &Report, decision: Decision) -> Result<Report, ReportsError> {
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
    decided(report).await
}
