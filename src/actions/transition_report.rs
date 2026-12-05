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

impl TransitionReport {
    /// The status the report moved from; `None` when it already was on `to` (nothing is written
    /// and no event fires). `report` is brought up to date either way.
    pub(crate) async fn execute(
        self,
        report: &mut Report,
        to: Status,
        decision: Option<&Decision>,
    ) -> Result<Option<Status>, ReportsError> {
        let strict = ReportsConfig::current()?.strict_transitions;
        let mut working = report.clone();
        let from = transaction(async || {
            sync_with_locked_row(&mut working).await?;
            let from = working.status;
            if from == to {
                return Ok(None);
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
            Ok(Some(from))
        })
        .await?;
        *report = working;
        if let Some(from) = from {
            ReportStatusChanged {
                report: report.clone(),
                status_before: from,
                status_now: to,
            }
            .dispatch()
            .await?;
        }
        Ok(from)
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
