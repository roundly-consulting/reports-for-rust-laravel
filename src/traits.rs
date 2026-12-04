//! The traits host models implement: a reporter ([`GivesReports`]) and a reportable subject
//! ([`HasReports`]). One model may implement both. Every method goes through
//! [`reports()`](crate::reports), so a fake sees each call.

use laravel::model::Model;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::data::NewReport;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::helper::{PendingReport, api, report};
use crate::models::Report;

fn reference<M: Model<Key = i64>>(model: &M) -> ModelRef {
    ModelRef::new(M::META.morph, RefKey::Int(*M::META.key.get(model)))
}

/// A host model that files reports (a user). Register it with
/// [`ReportsServiceProvider::reporter`](crate::ReportsServiceProvider::reporter) so a reference to
/// a missing row is refused.
pub trait GivesReports: Model<Key = i64> + Send + Sync + 'static {
    /// The reports it filed, oldest first.
    fn given_reports(&self) -> impl Future<Output = Result<Vec<Report>, ReportsError>> + Send {
        let me = reference(self);
        async move { api().await?.reports_by(&me).await }
    }

    /// Files a report about `subject` (under the default reason when `reason` is `None`).
    fn give_report_to(
        &self,
        subject: &ModelRef,
        description: Option<String>,
        reason: Option<String>,
    ) -> impl Future<Output = Result<Report, ReportsError>> + Send {
        let mut input = NewReport::about(subject.clone()).by(reference(self));
        input.description = description;
        input.reason = reason;
        async move { api().await?.create(input).await }
    }

    /// Starts a report about `subject`, filed by this model.
    fn report(&self, subject: &ModelRef) -> PendingReport {
        report(subject.clone()).by(reference(self))
    }
}

/// A host model reports are filed about (a post, a comment). Register it with
/// [`ReportsServiceProvider::reportable`](crate::ReportsServiceProvider::reportable) so filings
/// about one row serialise on its lock and a reference to a missing row is refused.
pub trait HasReports: Model<Key = i64> + Send + Sync + 'static {
    /// The reports about it, oldest first.
    fn reports(&self) -> impl Future<Output = Result<Vec<Report>, ReportsError>> + Send {
        let me = reference(self);
        async move { api().await?.reports_about(&me, None).await }
    }

    /// Its open reports (pending or in review), oldest first.
    fn pending_reports(&self) -> impl Future<Output = Result<Vec<Report>, ReportsError>> + Send {
        let me = reference(self);
        async move {
            let api = api().await?;
            let mut reports = api.reports_about(&me, None).await?;
            reports.retain(|report| report.status.is_open());
            Ok(reports)
        }
    }

    /// How many reports it has (on `status` when given).
    fn reports_count(&self, status: Option<Status>) -> impl Future<Output = Result<u64, ReportsError>> + Send {
        let me = reference(self);
        async move { api().await?.report_count(&me, status).await }
    }

    /// Whether it was ever reported.
    fn has_been_reported(&self) -> impl Future<Output = Result<bool, ReportsError>> + Send {
        let me = reference(self);
        async move { Ok(api().await?.report_count(&me, None).await? > 0) }
    }

    /// Whether `reporter` reported it.
    fn is_reported_by(&self, reporter: &ModelRef) -> impl Future<Output = Result<bool, ReportsError>> + Send {
        let (me, reporter) = (reference(self), reporter.clone());
        async move { api().await?.is_reported_by(&me, &reporter).await }
    }
}
