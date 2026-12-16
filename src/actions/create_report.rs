use laravel::model::create;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::config::ReportsConfig;
use crate::data::NewReport;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::events::ReportThresholdReached;
use crate::keys;
use crate::models::Report;
use crate::support::hosts::{HostModels, key};
use crate::support::{duplicates, reasons};

use super::locked_transaction;

/// Files a report (the PHP `CreateReportAction`). A registered subject or reporter that doesn't
/// exist is refused and the reason is checked; then, inside one transaction holding the toolkit's
/// lock on the reported subject (and its row lock when its type is registered), duplicates are refused
/// (`REPORTS_PREVENT_DUPLICATES` / `REPORTS_DUPLICATE_SCOPE`), the report is inserted and, with
/// `REPORTS_THRESHOLD` set, the subject's open reports are counted. `ReportThresholdReached`
/// fires after the commit.
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateReport;

impl CreateReport {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Files the report.
    ///
    /// # Errors
    ///
    /// [`ReportsError::UnsavedSubject`] / [`ReportsError::UnsavedReporter`],
    /// [`ReportsError::UnsupportedKey`], [`ReportsError::UnknownReason`] and
    /// [`ReportsError::Duplicate`].
    pub async fn execute(&self, input: NewReport) -> Result<Report, ReportsError> {
        let config = ReportsConfig::current()?;
        let hosts = package_toolkit_for_rust_laravel::app::resolve::<HostModels>().await?;
        let subject_id = key(&input.subject)?;
        // The subject as stored, so listeners get the key `report.reported()` gives.
        let subject = ModelRef::new(input.subject.kind.clone(), keys::to_ref(&subject_id));
        let reporter_id = input.reporter.as_ref().map(key).transpose()?;
        if hosts.exists(&input.subject, false).await? == Some(false) {
            return Err(ReportsError::UnsavedSubject);
        }
        if let Some(reporter) = &input.reporter
            && hosts.exists(reporter, false).await? == Some(false)
        {
            return Err(ReportsError::UnsavedReporter);
        }
        let reason = input
            .reason
            .clone()
            .unwrap_or_else(|| config.default_reason().to_owned());
        if !reasons::is_allowed(&config, &reason) {
            return Err(ReportsError::UnknownReason {
                slug: reason,
                allowed: reasons::all(&config),
            });
        }
        let threshold = config.threshold();

        // Filings about one subject serialise on the toolkit's lock on the stored reference (any
        // model type, registered or not): the next one's duplicate lookup and threshold count see
        // this one's committed row. (SQLite serialises writers anyway.)
        let (report, open_count) = locked_transaction(&subject, async || {
            // A registered subject's row is locked too, as PHP's `lockForUpdate`, and must exist.
            if hosts.exists(&input.subject, true).await? == Some(false) {
                return Err(ReportsError::UnsavedSubject);
            }
            if let Some(existing) = duplicates::stored(&config, &input).await? {
                return Err(ReportsError::Duplicate { existing: existing.id });
            }
            let report = create!(Report {
                reporter_type: input.reporter.as_ref().map(|reporter| reporter.kind.clone()),
                reporter_id,
                reported_type: Some(input.subject.kind.clone()),
                reported_id: Some(subject_id),
                status: Status::Pending,
                reason: reason.clone(),
                description: input.description.clone(),
                guest_identifier: input.guest_identifier.clone(),
            })
            .await?;
            let open_count = match threshold {
                Some(_) => Some(
                    Report::query()
                        .filter(Report::kept())
                        .filter(Report::about(&input.subject))
                        .filter(Report::open())
                        .count()
                        .await?,
                ),
                None => None,
            };
            Ok((report, open_count))
        })
        .await?;

        if let (Some(threshold), Some(count)) = (threshold, open_count)
            && count == threshold
        {
            ReportThresholdReached {
                subject,
                count,
                threshold,
            }
            .dispatch()
            .await?;
        }
        Ok(report)
    }
}
