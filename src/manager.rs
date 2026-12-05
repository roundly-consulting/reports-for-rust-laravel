//! The contract's implementation: thin methods that run an action or a read each.

use approvals_for_rust_laravel::ApprovalRequest;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::{ChangeReportStatus, CreateReport, OpenModeration, PruneReports, RejectReport, ResolveReport};
use crate::config::ReportsConfig;
use crate::contract::ReportsApi;
use crate::data::{Decision, Moderation, NewReport, Prune, ReasonOption, SubjectCount};
use crate::enums::Status;
use crate::error::ReportsError;
use crate::models::Report;
use crate::support::{reads, reasons};

/// The package's API (the PHP `ReportsManager`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ReportsManager;

#[async_trait]
impl ReportsApi for ReportsManager {
    async fn create(&self, input: NewReport) -> Result<Report, ReportsError> {
        CreateReport::new().execute(input).await
    }

    async fn moderate(&self, input: Moderation) -> Result<ApprovalRequest, ReportsError> {
        OpenModeration::new().execute(input).await
    }

    async fn resolve(&self, report: &Report, decision: Decision) -> Result<Report, ReportsError> {
        ResolveReport::new().execute(report, decision).await
    }

    async fn reject(&self, report: &Report, decision: Decision) -> Result<Report, ReportsError> {
        RejectReport::new().execute(report, decision).await
    }

    async fn change_status(&self, report: &Report, status: Status) -> Result<Report, ReportsError> {
        ChangeReportStatus::new().execute(report, status).await
    }

    async fn prune(&self, input: Prune) -> Result<u64, ReportsError> {
        PruneReports::new().execute(input).await
    }

    fn reasons(&self) -> Vec<ReasonOption> {
        reasons::options(&ReportsConfig::current())
    }

    fn reason_label(&self, slug: &str) -> String {
        reasons::label(slug)
    }

    fn default_reason(&self) -> String {
        ReportsConfig::current().default_reason().to_owned()
    }

    fn allows_reason(&self, slug: &str) -> bool {
        reasons::is_allowed(&ReportsConfig::current(), slug)
    }

    async fn reports_about(&self, subject: &ModelRef, status: Option<Status>) -> Result<Vec<Report>, ReportsError> {
        reads::about(subject, status).await
    }

    async fn open_reports_about(&self, subject: &ModelRef) -> Result<Vec<Report>, ReportsError> {
        reads::open_about(subject).await
    }

    async fn reports_by(&self, reporter: &ModelRef) -> Result<Vec<Report>, ReportsError> {
        reads::by(reporter).await
    }

    async fn report_count(&self, subject: &ModelRef, status: Option<Status>) -> Result<u64, ReportsError> {
        reads::count(subject, status).await
    }

    async fn is_reported_by(&self, subject: &ModelRef, reporter: &ModelRef) -> Result<bool, ReportsError> {
        reads::is_reported_by(subject, reporter).await
    }

    async fn open_counts(&self, minimum: u64) -> Result<Vec<SubjectCount>, ReportsError> {
        reads::open_counts(minimum).await
    }
}
