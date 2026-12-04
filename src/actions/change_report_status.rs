use crate::enums::Status;
use crate::error::ReportsError;
use crate::models::Report;

use super::transition_report::TransitionReport;

/// Moves a report to a status and fires `ReportStatusChanged` (the PHP
/// `ChangeReportStatusAction`). Staying on the current status is a no-op; with
/// `REPORTS_STRICT_TRANSITIONS` on, a move the status graph doesn't allow is refused. Reopening a
/// settled report (or sending it back into review) clears its resolution. While a moderation
/// request is open, a move out of the open statuses is refused: the moderators settle the report,
/// through resolve and reject.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChangeReportStatus {
    transition: TransitionReport,
}

impl ChangeReportStatus {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Moves `report` to `status`; the report as stored afterwards.
    ///
    /// # Errors
    ///
    /// [`ReportsError::ModeratorRequired`] for a move out of the open statuses while moderation
    /// is open, [`ReportsError::InvalidStatusTransition`] for a move the graph refuses.
    pub async fn execute(&self, report: &Report, status: Status) -> Result<Report, ReportsError> {
        if status.is_terminal() && report.is_under_moderation().await? {
            return Err(ReportsError::ModeratorRequired { report: report.id });
        }
        let mut report = report.clone();
        self.transition.execute(&mut report, status, None).await?;
        Ok(report)
    }
}
