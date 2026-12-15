use approvals_for_rust_laravel::{Approve, approvals};

use crate::data::Decision;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::events::ReportResolved;
use crate::models::Report;

use super::moderation::{decided, refused};
use super::transition_report::{Transition, TransitionReport};

/// Resolves a report (the PHP `ResolveReportAction`). While a moderation request is open, the
/// decision is recorded through approvals: only a moderator the request names (or a delegate of
/// one) may make it, its rule decides when the bar is met, and the approvals listener settles the
/// report; anyone else, a call without a resolver included, is refused. Otherwise the report
/// resolves at once, stamping the resolver, the note and the time; resolving it again is a no-op
/// that keeps the first decision.
#[derive(Debug, Clone, Copy, Default)]
pub struct ResolveReport {
    transition: TransitionReport,
}

impl ResolveReport {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves `report`; the report as stored afterwards.
    ///
    /// # Errors
    ///
    /// [`ReportsError::ModeratorRequired`] / [`ReportsError::NotAModerator`] while moderation is
    /// open, [`ReportsError::InvalidStatusTransition`] for a report the graph can't resolve.
    pub async fn execute(&self, report: &Report, decision: Decision) -> Result<Report, ReportsError> {
        // Checked under the report's row lock: a moderation request opened after the caller
        // looked still routes the decision to the moderators.
        let mut moved = report.clone();
        match self
            .transition
            .execute_unless_moderated(&mut moved, Status::Resolved, Some(&decision))
            .await?
        {
            Transition::UnderModeration => through_moderation(report, decision).await,
            Transition::Ran(from) => {
                if from.is_some() {
                    ReportResolved { report: moved.clone() }.dispatch().await?;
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
    let mut input = Approve::new(report.model_ref(), actor.clone());
    input.reason = decision.note;
    approvals()
        .await?
        .approve(input)
        .await
        .map_err(|error| refused(report, &actor, error))?;
    decided(report).await
}
