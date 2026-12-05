//! The package's API: what the [`reports()`](crate::reports) helper resolves.

use approvals_for_rust_laravel::ApprovalRequest;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::{Decision, Moderation, NewReport, Prune, ReasonOption, SubjectCount};
use crate::enums::Status;
use crate::error::ReportsError;
use crate::models::Report;

/// Everything the package offers an application: filing, moderating and settling reports,
/// pruning them, and reading them back. Host models come in as `{type, id}` references
/// ([`ModelRef`]).
#[async_trait]
pub trait ReportsApi: Send + Sync {
    /// Files a report.
    async fn create(&self, input: NewReport) -> Result<Report, ReportsError>;

    /// Opens multi-moderator sign-off on a report; approvals' request.
    async fn moderate(&self, input: Moderation) -> Result<ApprovalRequest, ReportsError>;

    /// Resolves a report (through its moderators while it is under moderation).
    async fn resolve(&self, report: &Report, decision: Decision) -> Result<Report, ReportsError>;

    /// Rejects a report (through its moderators while it is under moderation).
    async fn reject(&self, report: &Report, decision: Decision) -> Result<Report, ReportsError>;

    /// Moves a report to `status`, as `REPORTS_STRICT_TRANSITIONS` allows.
    async fn change_status(&self, report: &Report, status: Status) -> Result<Report, ReportsError>;

    /// Puts a report in review.
    async fn review(&self, report: &Report) -> Result<Report, ReportsError> {
        self.change_status(report, Status::InReview).await
    }

    /// Closes a report.
    async fn close(&self, report: &Report) -> Result<Report, ReportsError> {
        self.change_status(report, Status::Closed).await
    }

    /// Deletes old terminal reports; how many.
    async fn prune(&self, input: Prune) -> Result<u64, ReportsError>;

    /// The allowed reasons with their labels, in order.
    ///
    /// # Errors
    ///
    /// Outside a running application.
    fn reasons(&self) -> Result<Vec<ReasonOption>, ReportsError>;

    /// The label of a reason slug (the slug itself for a custom reason).
    fn reason_label(&self, slug: &str) -> String;

    /// The reason a report is filed under when none is given.
    ///
    /// # Errors
    ///
    /// Outside a running application.
    fn default_reason(&self) -> Result<String, ReportsError>;

    /// Whether a report may be filed under `slug`.
    ///
    /// # Errors
    ///
    /// Outside a running application.
    fn allows_reason(&self, slug: &str) -> Result<bool, ReportsError>;

    /// The reports about `subject` (on `status` when given), oldest first.
    async fn reports_about(&self, subject: &ModelRef, status: Option<Status>) -> Result<Vec<Report>, ReportsError>;

    /// The open reports (pending or in review) about `subject`, oldest first.
    async fn open_reports_about(&self, subject: &ModelRef) -> Result<Vec<Report>, ReportsError>;

    /// The reports `reporter` filed, oldest first.
    async fn reports_by(&self, reporter: &ModelRef) -> Result<Vec<Report>, ReportsError>;

    /// How many reports `subject` has (on `status` when given).
    async fn report_count(&self, subject: &ModelRef, status: Option<Status>) -> Result<u64, ReportsError>;

    /// Whether `reporter` reported `subject`.
    async fn is_reported_by(&self, subject: &ModelRef, reporter: &ModelRef) -> Result<bool, ReportsError>;

    /// The subjects with at least `minimum` open reports, most reported first.
    async fn open_counts(&self, minimum: u64) -> Result<Vec<SubjectCount>, ReportsError>;
}
