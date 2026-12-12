//! A recording test double for the API (the PHP `Reports::fake()`).

use std::sync::Mutex;

use approvals_for_rust_laravel::ApprovalRequest;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::contract::ReportsApi;
use crate::data::{Decision, Moderation, NewReport, Prune, ReasonOption, SubjectCount};
use crate::enums::Status;
use crate::error::ReportsError;
use crate::manager::ReportsManager;
use crate::models::Report;

/// One filed report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedReport {
    /// The report's key.
    pub report: crate::ReportId,
    /// What it is about.
    pub subject: ModelRef,
    /// Who filed it.
    pub reporter: Option<ModelRef>,
    /// The reason it was filed under.
    pub reason: String,
    /// The guest identifier.
    pub guest_identifier: Option<String>,
}

/// One resolve or reject call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedDecision {
    /// The report's key.
    pub report: crate::ReportId,
    /// Who decided.
    pub by: Option<ModelRef>,
    /// Why.
    pub note: Option<String>,
}

impl RecordedDecision {
    fn matches(&self, report: &Report, by: Option<&ModelRef>, note: Option<&str>) -> bool {
        self.report == report.id
            && by.is_none_or(|by| self.by.as_ref() == Some(by))
            && note.is_none_or(|note| self.note.as_deref() == Some(note))
    }
}

/// One status change (also `review` and `close`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordedStatusChange {
    /// The report's key.
    pub report: crate::ReportId,
    /// The status asked for.
    pub status: Status,
}

#[derive(Debug, Default)]
struct Records {
    reported: Vec<RecordedReport>,
    moderated: Vec<crate::ReportId>,
    resolved: Vec<RecordedDecision>,
    rejected: Vec<RecordedDecision>,
    status_changes: Vec<RecordedStatusChange>,
    pruned: Vec<Prune>,
}

/// The package's API for host tests: every call still runs (a Rust fake can't build model
/// instances, so it forwards to the manager) and is recorded once it succeeds, for the `assert_*`
/// helpers. A call the package refuses (an unknown reason, a duplicate, a forbidden move, a
/// prune without a window) fails before it is recorded, with the manager's error. The reason
/// reads answer for real.
///
/// ```ignore
/// let fake = Arc::new(ReportsFake::new());
/// app.swap_as(fake.clone() as Arc<dyn ReportsApi>);
/// // … run the code under test …
/// fake.assert_reported(&ModelRef::of(&post), Some(&ModelRef::of(&ada)), Some("spam"));
/// ```
#[derive(Debug, Default)]
pub struct ReportsFake {
    manager: ReportsManager,
    records: Mutex<Records>,
}

impl ReportsFake {
    /// An empty fake.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn record(&self, change: impl FnOnce(&mut Records)) {
        if let Ok(mut records) = self.records.lock() {
            change(&mut records);
        }
    }

    fn read<T>(&self, read: impl FnOnce(&Records) -> T) -> T
    where
        T: Default,
    {
        self.records.lock().map_or_default(|records| read(&records))
    }

    /// Every filed report, in order.
    pub fn reported(&self) -> Vec<RecordedReport> {
        self.read(|records| records.reported.clone())
    }

    /// Every resolve call, in order.
    pub fn resolved(&self) -> Vec<RecordedDecision> {
        self.read(|records| records.resolved.clone())
    }

    /// Every reject call, in order.
    pub fn rejected(&self) -> Vec<RecordedDecision> {
        self.read(|records| records.rejected.clone())
    }

    /// Every status change, in order.
    pub fn status_changes(&self) -> Vec<RecordedStatusChange> {
        self.read(|records| records.status_changes.clone())
    }

    /// Every prune, in order.
    pub fn pruned(&self) -> Vec<Prune> {
        self.read(|records| records.pruned.clone())
    }

    /// Asserts a report about `subject` was filed (by `by`, under `reason`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_reported(&self, subject: &ModelRef, by: Option<&ModelRef>, reason: Option<&str>) {
        let found = self.reported().iter().any(|record| {
            &record.subject == subject
                && by.is_none_or(|by| record.reporter.as_ref() == Some(by))
                && reason.is_none_or(|reason| record.reason == reason)
        });
        assert!(
            found,
            "Expected the subject to be reported{}{}.",
            if by.is_some() { " by the given reporter" } else { "" },
            reason.map_or_default(|reason| format!(" for [{reason}]"))
        );
    }

    /// Asserts no report was filed.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_reported(&self) {
        let count = self.reported().len();
        assert!(count == 0, "Expected no report to be filed, but {count} were.");
    }

    /// Asserts moderation was opened for `report`.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_moderated(&self, report: &Report) {
        let found = self.read(|records| records.moderated.contains(&report.id));
        assert!(found, "Expected moderation to be opened for the report.");
    }

    /// Asserts no moderation was opened.
    ///
    /// # Panics
    ///
    /// When some was.
    #[track_caller]
    pub fn assert_nothing_moderated(&self) {
        let none = self.read(|records| records.moderated.is_empty());
        assert!(none, "Expected no moderation to be opened.");
    }

    /// Asserts `report` was resolved (by `by`, with `note`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_resolved(&self, report: &Report, by: Option<&ModelRef>, note: Option<&str>) {
        let found = self.resolved().iter().any(|record| record.matches(report, by, note));
        assert!(found, "Expected the report to be resolved{}.", describe(by, note));
    }

    /// Asserts no report was resolved.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_resolved(&self) {
        assert!(self.resolved().is_empty(), "Expected no report to be resolved.");
    }

    /// Asserts `report` was rejected (by `by`, with `note`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_rejected(&self, report: &Report, by: Option<&ModelRef>, note: Option<&str>) {
        let found = self.rejected().iter().any(|record| record.matches(report, by, note));
        assert!(found, "Expected the report to be rejected{}.", describe(by, note));
    }

    /// Asserts no report was rejected.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_rejected(&self) {
        assert!(self.rejected().is_empty(), "Expected no report to be rejected.");
    }

    /// Asserts `report`'s status was changed (to `to`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_status_changed(&self, report: &Report, to: Option<Status>) {
        let found = self
            .status_changes()
            .iter()
            .any(|change| change.report == report.id && to.is_none_or(|to| change.status == to));
        match to {
            Some(to) => assert!(found, "Expected the report status to change to [{to}]."),
            None => assert!(found, "Expected the report status to change."),
        }
    }

    /// Asserts no status was changed.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_status_changed(&self) {
        assert!(self.status_changes().is_empty(), "Expected no report status to change.");
    }

    /// Asserts reports were pruned (with a `days` window and `force`, when given; a `days` of
    /// `None` on the record means the configured window was used).
    ///
    /// # Panics
    ///
    /// When they weren't.
    #[track_caller]
    pub fn assert_pruned(&self, days: Option<u64>, force: Option<bool>) {
        let found = self.pruned().iter().any(|prune| {
            days.is_none_or(|days| prune.days == Some(days)) && force.is_none_or(|force| prune.force == force)
        });
        assert!(
            found,
            "Expected reports to be pruned{}{}.",
            days.map_or_default(|days| format!(" with a {days}-day window")),
            match force {
                Some(true) => " permanently",
                Some(false) => " softly",
                None => "",
            }
        );
    }

    /// Asserts nothing was pruned.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_pruned(&self) {
        assert!(self.pruned().is_empty(), "Expected no reports to be pruned.");
    }
}

fn describe(by: Option<&ModelRef>, note: Option<&str>) -> String {
    format!(
        "{}{}",
        if by.is_some() { " by the given actor" } else { "" },
        note.map_or_default(|note| format!(" with note [{note}]"))
    )
}

#[async_trait]
impl ReportsApi for ReportsFake {
    async fn create(&self, input: NewReport) -> Result<Report, ReportsError> {
        let report = self.manager.create(input).await?;
        self.record(|records| {
            if let Some(subject) = report.reported() {
                records.reported.push(RecordedReport {
                    report: report.id,
                    subject,
                    reporter: report.reporter(),
                    reason: report.reason.clone(),
                    guest_identifier: report.guest_identifier.clone(),
                });
            }
        });
        Ok(report)
    }

    async fn moderate(&self, input: Moderation) -> Result<ApprovalRequest, ReportsError> {
        let report = input.report;
        let request = self.manager.moderate(input).await?;
        self.record(|records| records.moderated.push(report));
        Ok(request)
    }

    async fn resolve(&self, report: &Report, decision: Decision) -> Result<Report, ReportsError> {
        let record = RecordedDecision {
            report: report.id,
            by: decision.resolver.clone(),
            note: decision.note.clone(),
        };
        let report = self.manager.resolve(report, decision).await?;
        self.record(|records| records.resolved.push(record));
        Ok(report)
    }

    async fn reject(&self, report: &Report, decision: Decision) -> Result<Report, ReportsError> {
        let record = RecordedDecision {
            report: report.id,
            by: decision.resolver.clone(),
            note: decision.note.clone(),
        };
        let report = self.manager.reject(report, decision).await?;
        self.record(|records| records.rejected.push(record));
        Ok(report)
    }

    async fn change_status(&self, report: &Report, status: Status) -> Result<Report, ReportsError> {
        let changed = self.manager.change_status(report, status).await?;
        self.record(|records| {
            records.status_changes.push(RecordedStatusChange {
                report: report.id,
                status,
            });
        });
        Ok(changed)
    }

    async fn prune(&self, input: Prune) -> Result<u64, ReportsError> {
        let count = self.manager.prune(input).await?;
        self.record(|records| records.pruned.push(input));
        Ok(count)
    }

    fn reasons(&self) -> Result<Vec<ReasonOption>, ReportsError> {
        self.manager.reasons()
    }

    fn reason_label(&self, slug: &str) -> String {
        self.manager.reason_label(slug)
    }

    fn default_reason(&self) -> Result<String, ReportsError> {
        self.manager.default_reason()
    }

    fn allows_reason(&self, slug: &str) -> Result<bool, ReportsError> {
        self.manager.allows_reason(slug)
    }

    async fn reports_about(&self, subject: &ModelRef, status: Option<Status>) -> Result<Vec<Report>, ReportsError> {
        self.manager.reports_about(subject, status).await
    }

    async fn open_reports_about(&self, subject: &ModelRef) -> Result<Vec<Report>, ReportsError> {
        self.manager.open_reports_about(subject).await
    }

    async fn reports_by(&self, reporter: &ModelRef) -> Result<Vec<Report>, ReportsError> {
        self.manager.reports_by(reporter).await
    }

    async fn report_count(&self, subject: &ModelRef, status: Option<Status>) -> Result<u64, ReportsError> {
        self.manager.report_count(subject, status).await
    }

    async fn is_reported_by(&self, subject: &ModelRef, reporter: &ModelRef) -> Result<bool, ReportsError> {
        self.manager.is_reported_by(subject, reporter).await
    }

    async fn open_counts(&self, minimum: u64) -> Result<Vec<SubjectCount>, ReportsError> {
        self.manager.open_counts(minimum).await
    }
}
