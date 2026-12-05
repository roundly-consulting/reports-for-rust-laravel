use approvals_for_rust_laravel::{ApprovalRequest, OpenRequest, approvals};

use crate::config::ReportsConfig;
use crate::data::Moderation;
use crate::error::ReportsError;
use crate::models::Report;

use super::transaction;

/// Opens an approvals request requiring the moderators to sign off on a report (the PHP
/// `OpenModerationAction`). Their decisions (resolve or reject by a moderator) count towards it,
/// and the approvals listener moves the report once the rule settles it.
///
/// Only an open report (pending or in review) with no pending moderation request can be
/// moderated. Both are checked under the report's row lock, against its stored status, so two
/// concurrent opens can't both pass.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenModeration;

impl OpenModeration {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Opens the moderation request; approvals' request.
    ///
    /// # Errors
    ///
    /// [`ReportsError::MissingModerators`] without moderators,
    /// [`ReportsError::ModerationOfSettledReport`] / [`ReportsError::ModerationAlreadyOpen`] for
    /// a report that can't be moderated, [`ReportsError::MissingReport`] for one that isn't
    /// stored, and approvals' refusals (a quorum the moderators can never meet) as
    /// [`ReportsError::Approvals`].
    pub async fn execute(&self, input: Moderation) -> Result<ApprovalRequest, ReportsError> {
        if input.moderators.is_empty() {
            return Err(ReportsError::MissingModerators { report: input.report });
        }
        let config = ReportsConfig::current()?;
        let rule = input.rule.unwrap_or(config.moderation_default_rule.0);
        let quorum = input.quorum.or_else(|| {
            config
                .moderation_default_quorum
                .0
                .map(|quorum| i64::try_from(quorum).unwrap_or(i64::MAX))
        });
        transaction(async || {
            let report = Report::query()
                .filter(Report::id.eq(input.report))
                .lock_for_update()
                .first()
                .await?
                .ok_or(ReportsError::MissingReport(input.report))?;
            if !report.status.is_open() {
                return Err(ReportsError::ModerationOfSettledReport {
                    report: report.id,
                    status: report.status,
                });
            }
            if report.is_under_moderation().await? {
                return Err(ReportsError::ModerationAlreadyOpen { report: report.id });
            }
            let request = OpenRequest::new(report.model_ref())
                .from(input.moderators.clone())
                .rule(rule, quorum);
            Ok(approvals().await?.open_request(request).await?)
        })
        .await
    }
}
