use approvals_for_rust_laravel::{Approve, approvals};

use crate::data::Decision;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::events::ReportResolved;
use crate::models::Report;

use super::moderation::{decided, refused};
use super::transition_report::TransitionReport;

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
        if report.is_under_moderation().await? {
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
            return decided(report).await;
        }
        let mut report = report.clone();
        if self
            .transition
            .execute(&mut report, Status::Resolved, Some(&decision))
            .await?
            .is_some()
        {
            ReportResolved { report: report.clone() }.dispatch().await?;
        }
        Ok(report)
    }
}
