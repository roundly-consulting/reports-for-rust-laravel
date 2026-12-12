use approvals_for_rust_laravel::{ApprovalRequest, ApprovalStatus, HasApprovals, RequiresApproval};
use laravel::db::{Condition, col};
use laravel::model::{Faker, IntoCreate, create, factory, model, update};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::enums::{Reason, Status};
use crate::error::ReportsError;
use crate::helper::api;
use crate::keys::{self, HostKey, ReportId};

/// One report about a host model (`reports`): who filed it (a reporter, a guest identifier, or
/// nobody), what it is about, its reason and status, and who settled it. Soft-deleted when pruned,
/// like the PHP twin's: `Report::query()` sees every row, [`Report::kept`] is the live-rows filter.
///
/// Stored in approvals under the morph name `report`: a moderated report is an approvals subject.
#[model(morph = "report")]
pub struct Report {
    /// The key: an integer, or a UUID / ULID in the `uuid-keys` / `ulid-keys` build.
    pub id: ReportId,
    /// The reporter's morph name; `None` for a guest or anonymous report.
    pub reporter_type: Option<String>,
    /// The reporter's key.
    pub reporter_id: Option<HostKey>,
    /// The reported subject's morph name.
    pub reported_type: Option<String>,
    /// The reported subject's key.
    pub reported_id: Option<HostKey>,
    /// The resolver's morph name; `None` for a system decision.
    pub resolved_by_type: Option<String>,
    /// The resolver's key.
    pub resolved_by_id: Option<HostKey>,
    /// Where it is in its lifecycle.
    #[default]
    pub status: Status,
    /// The reason slug (a [`Reason`] or a configured custom slug).
    pub reason: String,
    /// What the reporter wrote.
    pub description: Option<String>,
    /// What the resolver wrote.
    pub resolution_note: Option<String>,
    /// A hashed IP or email that dedupes guest reports.
    pub guest_identifier: Option<String>,
    /// When it was resolved or rejected.
    pub resolved_at: Option<Timestamp>,
    /// When it was filed.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was pruned (soft-deleted).
    pub deleted_at: Option<Timestamp>,
}

impl HasApprovals for Report {}

impl RequiresApproval for Report {}

fn reference(kind: Option<&String>, id: Option<&HostKey>) -> Option<ModelRef> {
    match (kind, id) {
        (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), keys::to_ref(id))),
        _ => None,
    }
}

impl Report {
    /// Rows not pruned: `deleted_at IS NULL` (the PHP `SoftDeletes` scope).
    #[must_use]
    pub fn kept() -> Condition {
        col("reports.deleted_at").is_null()
    }

    /// The pruned rows only (the PHP `onlyTrashed()`).
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("reports.deleted_at").is_not_null()
    }

    /// Reports on `status` (the PHP `withStatus` scope).
    #[must_use]
    pub fn with_status(status: Status) -> Condition {
        Self::status.eq(status)
    }

    /// Reports filed under `reason` (the PHP `withReason` scope).
    #[must_use]
    pub fn with_reason(reason: impl Into<String>) -> Condition {
        Self::reason.eq(reason.into())
    }

    /// Pending reports.
    #[must_use]
    pub fn pending() -> Condition {
        Self::with_status(Status::Pending)
    }

    /// Resolved reports.
    #[must_use]
    pub fn resolved() -> Condition {
        Self::with_status(Status::Resolved)
    }

    /// Rejected reports.
    #[must_use]
    pub fn rejected() -> Condition {
        Self::with_status(Status::Rejected)
    }

    /// Open reports: pending or in review.
    #[must_use]
    pub fn open() -> Condition {
        Self::status.is_in(Status::OPEN)
    }

    /// Reports about `subject`. A key this build doesn't store, or a non-canonical spelling of
    /// one (`"05"`), matches nothing.
    #[must_use]
    pub fn about(subject: &ModelRef) -> Condition {
        match keys::parse(&subject.id) {
            Some(id) => Self::reported_type.eq(Some(subject.kind.clone())) & Self::reported_id.eq(Some(id)),
            None => laravel::db::any(Vec::<Condition>::new()),
        }
    }

    /// Reports filed by `reporter`. A key this build doesn't store matches nothing.
    #[must_use]
    pub fn by(reporter: &ModelRef) -> Condition {
        match keys::parse(&reporter.id) {
            Some(id) => Self::reporter_type.eq(Some(reporter.kind.clone())) & Self::reporter_id.eq(Some(id)),
            None => laravel::db::any(Vec::<Condition>::new()),
        }
    }

    /// Who filed it; `None` for a guest or anonymous report.
    #[must_use]
    pub fn reporter(&self) -> Option<ModelRef> {
        reference(self.reporter_type.as_ref(), self.reporter_id.as_ref())
    }

    /// What it is about.
    #[must_use]
    pub fn reported(&self) -> Option<ModelRef> {
        reference(self.reported_type.as_ref(), self.reported_id.as_ref())
    }

    /// Who settled it; `None` while open or for a system decision.
    #[must_use]
    pub fn resolved_by(&self) -> Option<ModelRef> {
        reference(self.resolved_by_type.as_ref(), self.resolved_by_id.as_ref())
    }

    /// This report as a host-model reference (`report`, its key): what approvals stores.
    #[must_use]
    pub fn model_ref(&self) -> ModelRef {
        ModelRef::new(<Self as laravel::model::Model>::META.morph, keys::to_ref(&self.id))
    }

    /// Whether it was pruned.
    #[must_use]
    pub fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Whether a moderation request (an approvals request on this report) is still open. While it
    /// is, only the moderators it names settle the report.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn is_under_moderation(&self) -> Result<bool, ReportsError> {
        Ok(ApprovalRequest::query()
            .filter(ApprovalRequest::of(&self.model_ref()))
            .filter(ApprovalRequest::status.eq(ApprovalStatus::Pending))
            .filter(ApprovalRequest::kept())
            .exists()
            .await?)
    }

    /// Moves it to `status` through the API (`reports().change_status`), so a fake records it.
    ///
    /// # Errors
    ///
    /// As [`ReportsApi::change_status`](crate::ReportsApi::change_status).
    pub async fn change_status_to(&mut self, status: Status) -> Result<(), ReportsError> {
        *self = api().await?.change_status(self, status).await?;
        Ok(())
    }

    /// Soft-deletes it.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn trash(&mut self) -> Result<(), ReportsError> {
        update!(self {
            deleted_at: Some(laravel::now().timestamp())
        })
        .await?;
        Ok(())
    }

    /// Restores a soft-deleted report.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn restore(&mut self) -> Result<(), ReportsError> {
        update!(self { deleted_at: None }).await?;
        Ok(())
    }

    /// Deletes it permanently.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn force_delete(self) -> Result<(), ReportsError> {
        self.delete().await?;
        Ok(())
    }
}

/// Builds reports: pending, about nothing, by nobody, for spam (the PHP `ReportFactory`).
#[factory(Report)]
pub struct ReportFactory;

impl ReportFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Report> {
        create!(Report {
            status: Status::Pending,
            reason: Reason::Spam.as_str(),
            description: Some(fake.sentence()),
        })
    }

    /// Filed by `reporter` (the PHP `forReporter`).
    ///
    /// # Panics
    ///
    /// When the reference's key isn't one this build stores ([`HostKey`]).
    #[must_use]
    pub fn for_reporter(self, reporter: &ModelRef) -> Self {
        let (kind, id) = parts(reporter);
        self.state(move |report, _| report.reporter_type(Some(kind.clone())).reporter_id(Some(id)))
    }

    /// About `subject` (the PHP `against`).
    ///
    /// # Panics
    ///
    /// When the reference's key isn't one this build stores.
    #[must_use]
    pub fn against(self, subject: &ModelRef) -> Self {
        let (kind, id) = parts(subject);
        self.state(move |report, _| report.reported_type(Some(kind.clone())).reported_id(Some(id)))
    }

    /// Filed under `reason`.
    #[must_use]
    pub fn reason(self, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        self.state(move |report, _| report.reason(reason.clone()))
    }

    /// On `status`.
    #[must_use]
    pub fn status(self, status: Status) -> Self {
        self.state(move |report, _| report.status(status))
    }

    /// Pending.
    #[must_use]
    pub fn pending(self) -> Self {
        self.status(Status::Pending)
    }

    /// In review.
    #[must_use]
    pub fn in_review(self) -> Self {
        self.status(Status::InReview)
    }

    /// Resolved now, by `by` when given.
    ///
    /// # Panics
    ///
    /// When the reference's key isn't one this build stores.
    #[must_use]
    pub fn resolved(self, by: Option<&ModelRef>) -> Self {
        let by = by.map(parts);
        self.state(move |report, _| {
            report
                .status(Status::Resolved)
                .resolved_by_type(by.as_ref().map(|(kind, _)| kind.clone()))
                .resolved_by_id(by.as_ref().map(|(_, id)| *id))
                .resolved_at(Some(laravel::now().timestamp()))
        })
    }

    /// Rejected now.
    #[must_use]
    pub fn rejected(self) -> Self {
        self.state(|report, _| {
            report
                .status(Status::Rejected)
                .resolved_at(Some(laravel::now().timestamp()))
        })
    }

    /// Closed.
    #[must_use]
    pub fn closed(self) -> Self {
        self.status(Status::Closed)
    }

    /// Filed by a guest with `identifier` (a random hash when `None`).
    #[must_use]
    pub fn guest(self, identifier: Option<&str>) -> Self {
        let identifier = identifier.map(str::to_owned);
        self.state(move |report, fake| {
            let identifier = identifier
                .clone()
                .unwrap_or_else(|| format!("{:064x}", fake.number(0_u64..=u64::MAX)));
            report
                .reporter_type(None::<String>)
                .reporter_id(None::<HostKey>)
                .guest_identifier(Some(identifier))
        })
    }

    /// Already pruned (`deleted_at` set).
    #[must_use]
    pub fn trashed(self) -> Self {
        self.state(|report, _| report.deleted_at(Some(laravel::now().timestamp())))
    }
}

// A factory is test tooling: a string key here is a mistake in the test, not host input.
#[allow(clippy::panic)]
fn parts(reference: &ModelRef) -> (String, HostKey) {
    match keys::parse(&reference.id) {
        Some(id) => (reference.kind.clone(), id),
        None => panic!(
            "the reports columns hold {} keys; [{}] has the key [{}]",
            keys::described(),
            reference.kind,
            reference.id
        ),
    }
}
