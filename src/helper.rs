//! The facade stand-ins: the API as registered in the container, and the fluent builders over it
//! (the PHP `Reports::report()`, `Reports::from()` and `Reports::moderate()`).

use approvals_for_rust_laravel::{ApprovalRequest, ApprovalRule};
use laravel::container::Inject;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::contract::ReportsApi;
use crate::data::{Moderation, NewReport};
use crate::error::ReportsError;
use crate::models::Report;

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication) outside a running
/// application (never a panic), or the container's error when the provider isn't registered.
pub async fn reports() -> laravel::Result<Inject<dyn ReportsApi>> {
    package_toolkit_for_rust_laravel::app::resolve::<dyn ReportsApi>().await
}

/// [`reports()`], with the package's error.
pub(crate) async fn api() -> Result<Inject<dyn ReportsApi>, ReportsError> {
    Ok(reports().await?)
}

/// Starts a report about `subject`: finish it with [`PendingReport::by`] or
/// [`PendingReport::as_guest`], [`PendingReport::reason`] and [`PendingReport::create`].
pub fn report(subject: ModelRef) -> PendingReport {
    PendingReport {
        input: NewReport::about(subject),
    }
}

/// Starts a report filed by `reporter` (the PHP `Reports::from($reporter)`): name what it is
/// about with [`ReporterFirst::about`], then finish it as a [`PendingReport`].
pub fn report_from(reporter: ModelRef) -> ReporterFirst {
    ReporterFirst { reporter }
}

/// A report started from its reporter: [`about`](Self::about) names the subject.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct ReporterFirst {
    reporter: ModelRef,
}

impl ReporterFirst {
    /// About `subject`: the report, ready for a reason and [`PendingReport::create`].
    pub fn about(self, subject: ModelRef) -> PendingReport {
        report(subject).by(self.reporter)
    }
}

/// Starts multi-moderator sign-off on `report`: finish it with [`PendingModeration::requiring`]
/// and [`PendingModeration::open`].
pub fn moderate(report: &Report) -> PendingModeration {
    PendingModeration {
        input: Moderation::of(report),
    }
}

/// A report being built (the PHP `PendingReport`). [`create`](Self::create) goes through
/// [`reports()`], so a fake sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct PendingReport {
    input: NewReport,
}

impl PendingReport {
    /// About `subject` instead.
    pub fn about(mut self, subject: ModelRef) -> Self {
        self.input.subject = subject;
        self
    }

    /// Filed by `reporter`.
    pub fn by(mut self, reporter: ModelRef) -> Self {
        self.input = self.input.by(reporter);
        self
    }

    /// Filed by a guest known by `identifier`.
    pub fn as_guest(mut self, identifier: impl Into<String>) -> Self {
        self.input = self.input.as_guest(identifier);
        self
    }

    /// Filed under `reason`: a [`Reason`](crate::Reason) or a configured slug.
    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.input = self.input.reason(reason);
        self
    }

    /// With the reporter's description.
    pub fn because(mut self, description: impl Into<String>) -> Self {
        self.input = self.input.because(description);
        self
    }

    /// The input it files.
    #[must_use]
    pub fn input(&self) -> &NewReport {
        &self.input
    }

    /// Files it.
    ///
    /// # Errors
    ///
    /// As [`ReportsApi::create`].
    pub async fn create(self) -> Result<Report, ReportsError> {
        api().await?.create(self.input).await
    }
}

/// Moderation being set up (the PHP `PendingModeration`). [`open`](Self::open) goes through
/// [`reports()`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct PendingModeration {
    input: Moderation,
}

impl PendingModeration {
    /// The moderators whose sign-off the report requires.
    pub fn requiring(mut self, moderators: impl IntoIterator<Item = ModelRef>) -> Self {
        self.input = self.input.requiring(moderators);
        self
    }

    /// The approval rule (`REPORTS_MODERATION_DEFAULT_RULE` otherwise).
    pub fn rule(mut self, rule: ApprovalRule) -> Self {
        self.input = self.input.rule(rule);
        self
    }

    /// The quorum (`REPORTS_MODERATION_DEFAULT_QUORUM` otherwise).
    pub fn quorum(mut self, quorum: i64) -> Self {
        self.input = self.input.quorum(quorum);
        self
    }

    /// Opens the moderation request.
    ///
    /// # Errors
    ///
    /// As [`ReportsApi::moderate`].
    pub async fn open(self) -> Result<ApprovalRequest, ReportsError> {
        api().await?.moderate(self.input).await
    }
}
