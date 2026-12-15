use crate::config::ReportsConfig;
use crate::data::Decision;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::events::ReportStatusChanged;
use crate::models::Report;
use laravel::model::update;

use super::{now, transaction};

/// Moves a report to a status in one locked step: the one place a report's status and its
/// resolution are written (the PHP `TransitionReportAction`).
///
/// Inside a transaction the row is re-read under a lock, and the move is checked against that
/// stored status rather than the caller's (possibly stale) copy; only then are the status and
/// the resolution written, together. So a refused move writes nothing, and two concurrent
/// decisions apply once: the second one finds the report already moved.
///
/// - Into resolved or rejected with a decision: stamps the decider, the note and the time.
/// - Into an open status (a reopen, or back into review): clears the resolution.
/// - Into closed: keeps the resolution it closes out.
///
/// Fires `ReportStatusChanged` once the move is committed.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TransitionReport;

/// What [`TransitionReport::execute_unless_moderated`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transition {
    /// The move ran: the status the report moved from, `None` for a no-op.
    Ran(Option<Status>),
    /// Nothing was written: the report is under moderation, so the move into a terminal status
    /// belongs to its moderators.
    UnderModeration,
}

impl TransitionReport {
    /// The status the report moved from; `None` when it already was on `to` (nothing is written
    /// and no event fires). `report` is brought up to date either way.
    ///
    /// The approvals listener's move: it runs once the moderation request settled, so it doesn't
    /// check for one.
    pub(crate) async fn execute(
        self,
        report: &mut Report,
        to: Status,
        decision: Option<&Decision>,
    ) -> Result<Option<Status>, ReportsError> {
        match self.run(report, to, decision, false).await? {
            Transition::Ran(from) => Ok(from),
            Transition::UnderModeration => Ok(None),
        }
    }

    /// [`execute`](Self::execute) for everyone but the approvals listener: a move into a terminal
    /// status is refused while a moderation request is open, checked under the row lock, so a
    /// request opened after the caller looked still holds the report for its moderators.
    pub(crate) async fn execute_unless_moderated(
        self,
        report: &mut Report,
        to: Status,
        decision: Option<&Decision>,
    ) -> Result<Transition, ReportsError> {
        self.run(report, to, decision, true).await
    }

    async fn run(
        self,
        report: &mut Report,
        to: Status,
        decision: Option<&Decision>,
        unless_moderated: bool,
    ) -> Result<Transition, ReportsError> {
        let strict = ReportsConfig::current()?.strict_transitions;
        let mut working = report.clone();
        let outcome = transaction(async || {
            sync_with_locked_row(&mut working).await?;
            // `OpenModeration` writes its request under this lock: a request is either committed
            // and seen here, or waits for this move and then finds a settled report.
            if unless_moderated && to.is_terminal() && working.is_under_moderation().await? {
                return Ok(Transition::UnderModeration);
            }
            let from = working.status;
            if from == to {
                return Ok(Transition::Ran(None));
            }
            if strict && !from.can_transition_to(to) {
                return Err(ReportsError::InvalidStatusTransition {
                    report: working.id,
                    from,
                    to,
                });
            }
            if to.is_open() {
                update!(working {
                    status: to,
                    resolved_by_type: None::<String>,
                    resolved_by_id: None::<crate::keys::HostKey>,
                    resolution_note: None::<String>,
                    resolved_at: None,
                })
                .await?;
            } else if let Some(decision) = decision.filter(|_| to != Status::Closed) {
                let resolver = decision.resolver.as_ref();
                let resolver_id = resolver.map(crate::support::hosts::key).transpose()?;
                update!(working {
                    status: to,
                    resolved_by_type: resolver.map(|resolver| resolver.kind.clone()),
                    resolved_by_id: resolver_id,
                    resolution_note: decision.note.clone(),
                    resolved_at: Some(now()),
                })
                .await?;
            } else {
                update!(working { status: to }).await?;
            }
            Ok(Transition::Ran(Some(from)))
        })
        .await?;
        *report = working;
        if let Transition::Ran(Some(from)) = outcome {
            ReportStatusChanged {
                report: report.clone(),
                status_before: from,
                status_now: to,
            }
            .dispatch()
            .await?;
        }
        Ok(outcome)
    }
}

/// Locks the row and adopts what is stored for the fields this action owns, so the decision is
/// made on the committed status and a no-op returns the stored resolution.
async fn sync_with_locked_row(report: &mut Report) -> Result<(), ReportsError> {
    let stored = Report::query()
        .filter(Report::id.eq(report.id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(ReportsError::MissingReport(report.id))?;
    report.status = stored.status;
    report.resolved_by_type = stored.resolved_by_type;
    report.resolved_by_id = stored.resolved_by_id;
    report.resolution_note = stored.resolution_note;
    report.resolved_at = stored.resolved_at;
    report.updated_at = stored.updated_at;
    Ok(())
}

#[cfg(all(test, not(any(feature = "uuid-keys", feature = "ulid-keys"))))]
mod tests {
    use approvals_for_rust_laravel::ApprovalsServiceProvider;
    use laravel::testing::prelude::*;
    use package_toolkit_for_rust_laravel::reference::ModelRef;

    use super::*;
    use crate::actions::{CreateReport, OpenModeration};
    use crate::data::{Moderation, NewReport};

    fn create() -> Application {
        testing_for_rust_laravel::app::configure(env!("CARGO_MANIFEST_DIR"), ApprovalsServiceProvider::new())
            .with_providers(|providers| {
                providers.add(crate::ReportsServiceProvider::new());
            })
            .with_envs([("DB_CONNECTION", "sqlite"), ("DATABASE_URL", "sqlite::memory:")])
            .refresh_database()
            .create()
    }

    /// The chat review's race, replayed: the caller saw no moderation (its copy is from before
    /// the request opened), but the check under the row lock does, so nothing is settled.
    #[laravel::test(app = create)]
    async fn a_move_into_a_terminal_status_rechecks_moderation_under_the_lock(app: Application) -> laravel::Result<()> {
        let _ = &app;
        let report = CreateReport::new()
            .execute(NewReport::about(ModelRef::new("Post", 1_i64)))
            .await?;
        let stale = report.clone();
        OpenModeration::new()
            .execute(Moderation::of(&report).requiring([ModelRef::new("User", 9_i64)]))
            .await?;

        for to in [Status::Resolved, Status::Rejected, Status::Closed] {
            let mut copy = stale.clone();
            let decision = Decision::new().by(ModelRef::new("User", 2_i64));
            let outcome = TransitionReport
                .execute_unless_moderated(&mut copy, to, Some(&decision))
                .await?;
            assert_eq!(outcome, Transition::UnderModeration, "{to}");
        }
        let stored = Report::query().find(report.id).await?.expect("stored");
        assert_eq!(stored.status, Status::Pending);
        assert!(stored.resolved_at.is_none());

        // An open status stays reachable while moderation runs.
        let mut copy = stale.clone();
        let outcome = TransitionReport
            .execute_unless_moderated(&mut copy, Status::InReview, None)
            .await?;
        assert_eq!(outcome, Transition::Ran(Some(Status::Pending)));
        Ok(())
    }
}
