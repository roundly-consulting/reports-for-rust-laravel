//! Mirrors approvals' outcome onto the reports status (the PHP `SyncReportStatusFromApproval`).

use approvals_for_rust_laravel::events::ApprovalRequestResolved;
use approvals_for_rust_laravel::{Approval, ApprovalStatus};
use laravel::event::{Event, listener};
use laravel::model::Model;

use crate::actions::transition_report::TransitionReport;
use crate::data::Decision;
use crate::enums::Status;
use crate::error::{ReportsError, framework};
use crate::events::{ReportRejected, ReportResolved};
use crate::models::Report;

/// When a moderation request resolves, moves its report: approved → resolved, rejected →
/// rejected, stamping the deciding moderator and their reason, and re-emits the reports events,
/// so the event surface is the same however the decision arrived. Cancelled and expired requests,
/// requests about anything but a report, a report already on the outcome and one the strict graph
/// can't move there are left alone.
///
/// Runs where approvals dispatches the event: inside its transaction, as in the PHP twin, so a
/// failure here rolls the decision back too.
#[listener]
pub async fn sync_report_status_from_approval(event: Event<ApprovalRequestResolved>) -> laravel::Result<()> {
    sync(&event).await.map_err(framework)
}

async fn sync(event: &ApprovalRequestResolved) -> Result<(), ReportsError> {
    let request = &event.request;
    if request.subject_type.as_deref() != Some(Report::META.morph) {
        return Ok(());
    }
    let target = match request.status {
        ApprovalStatus::Approved => Status::Resolved,
        ApprovalStatus::Rejected => Status::Rejected,
        ApprovalStatus::Pending | ApprovalStatus::Cancelled | ApprovalStatus::Expired => return Ok(()),
    };
    let Some(id) = request.subject_id else {
        return Ok(());
    };
    let Some(mut report) = Report::query().filter(Report::kept()).find(id).await? else {
        return Ok(());
    };
    let decision = request
        .decisions()
        .filter(Approval::status.eq(request.status))
        .order_by(Approval::id.desc())
        .first()
        .await?
        .map_or_else(Decision::new, |approval| Decision {
            resolver: Some(approval.actor()),
            note: approval.reason,
        });
    let moved = match TransitionReport.execute(&mut report, target, Some(&decision)).await {
        Ok(moved) => moved,
        Err(ReportsError::InvalidStatusTransition { .. }) => return Ok(()),
        Err(error) => return Err(error),
    };
    if moved.is_some() {
        if target == Status::Resolved {
            ReportResolved { report }.dispatch().await?;
        } else {
            ReportRejected { report }.dispatch().await?;
        }
    }
    Ok(())
}
