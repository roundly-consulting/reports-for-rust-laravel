//! The package's one error type, with the PHP twin's exception messages.

use approvals_for_rust_laravel::ApprovalsError;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::enums::Status;

/// Everything the reports API can fail with. Each variant is one of the PHP twin's exception
/// factories (named in its doc), with the same message.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
#[non_exhaustive]
pub enum ReportsError {
    /// `DuplicateReportException`: the reporter (or guest) already reported the subject.
    #[error("A report against this subject already exists [{existing}].")]
    #[status(409)]
    Duplicate {
        /// The earlier report's key.
        existing: crate::ReportId,
    },

    /// `InvalidStatusTransitionException`: the status graph doesn't allow the move.
    #[error("Cannot transition report [{report}] from [{from}] to [{to}].")]
    #[status(409)]
    InvalidStatusTransition {
        /// The report's key.
        report: crate::ReportId,
        /// Its stored status.
        from: Status,
        /// The status asked for.
        to: Status,
    },

    /// `MissingModeratorsException`: moderation needs at least one moderator.
    #[error("Cannot open moderation for report [{report}] without any moderators.")]
    #[status(422)]
    MissingModerators {
        /// The report's key.
        report: crate::ReportId,
    },

    /// `MissingPruneWindowException`: neither a window nor `REPORTS_PRUNE_AFTER_DAYS` is set.
    #[error("No prune window given and reports.prune_after_days is not configured.")]
    #[status(422)]
    MissingPruneWindow,

    /// `ModerationNotAllowedException::settled()`: the report is already settled.
    #[error("Cannot open moderation for report [{report}]: it is already settled [{status}].")]
    #[status(409)]
    ModerationOfSettledReport {
        /// The report's key.
        report: crate::ReportId,
        /// Its stored status.
        status: Status,
    },

    /// `ModerationNotAllowedException::alreadyOpen()`: a moderation request is still pending.
    #[error("Cannot open moderation for report [{report}]: it already has a pending moderation request.")]
    #[status(409)]
    ModerationAlreadyOpen {
        /// The report's key.
        report: crate::ReportId,
    },

    /// `ModeratorRequiredException::withoutActor()`: the report is under moderation and the call
    /// named no moderator (a system decision, or a raw move out of the open statuses).
    #[error("Report [{report}] is under moderation: only one of its moderators can resolve or reject it.")]
    #[status(403)]
    ModeratorRequired {
        /// The report's key.
        report: crate::ReportId,
    },

    /// `ModeratorRequiredException::notAModerator()`: the actor is not a moderator of the report's
    /// open moderation request (nor a delegate of one). `source` is approvals' refusal.
    #[error(
        "The actor [{}#{}] is not a moderator of report [{report}], which is under moderation.",
        actor.kind,
        actor.id
    )]
    #[status(403)]
    NotAModerator {
        /// The report's key.
        report: crate::ReportId,
        /// Who tried to decide.
        actor: ModelRef,
        /// Approvals' refusal.
        #[source]
        source: Box<ApprovalsError>,
    },

    /// `UnknownReportReasonException`: the reason isn't allowed.
    #[error("Unknown report reason [{slug}]. Allowed reasons: [{}].", .allowed.join(", "))]
    #[status(422)]
    UnknownReason {
        /// The refused slug.
        slug: String,
        /// The allowed slugs.
        allowed: Vec<String>,
    },

    /// The PHP `FilingGuard`: the subject is a registered reportable that doesn't exist.
    #[error("A report requires a saved subject.")]
    #[status(422)]
    UnsavedSubject,

    /// The PHP `FilingGuard`: the reporter is a registered reporter that doesn't exist.
    #[error("A report requires a saved reporter.")]
    #[status(422)]
    UnsavedReporter,

    /// A host model reference whose key isn't one the reports columns hold: an integer
    /// (`REPORTS_KEY_TYPE=bigint`), a UUID or a ULID with the `uuid-keys` / `ulid-keys` feature,
    /// each in its canonical spelling (`"05"` is refused, `"5"` names row 5).
    #[error("Only {} model keys are supported, [{}#{}] given.", crate::keys::described(), .0.kind, .0.id)]
    #[status(422)]
    UnsupportedKey(ModelRef),

    /// A report that isn't stored (it was deleted since it was read).
    #[error("Report [{0}] does not exist.")]
    #[status(404)]
    MissingReport(crate::ReportId),

    /// An approvals refusal while opening or deciding moderation, such as a quorum the moderators
    /// can never meet (422) or a finished round (409). Responds with approvals' own status.
    #[error(transparent)]
    // The derive's status expression sees the error as `__laravel_error`; `tests/errors.rs` pins
    // that approvals' status comes through.
    #[status(approvals_status(__laravel_error))]
    Approvals(Box<ApprovalsError>),

    /// A setting the package can't run with (the PHP `InvalidConfigurationException`).
    #[error("{0}")]
    #[status(500)]
    InvalidConfiguration(ConfigError),

    /// A framework error: the database or the container failed.
    #[error("{0}")]
    #[status(500)]
    Framework(laravel::Error),
}

impl From<laravel::Error> for ReportsError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl From<ApprovalsError> for ReportsError {
    fn from(error: ApprovalsError) -> Self {
        match error {
            ApprovalsError::Framework(inner) => Self::lift(inner),
            other => Self::Approvals(Box::new(other)),
        }
    }
}

impl From<ConfigError> for ReportsError {
    fn from(error: ConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl ReportsError {
    /// The package error inside a framework error (one that crossed a transaction or a
    /// listener), else the framework error itself.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        if let Some(reports) = error.downcast_ref::<Self>() {
            return reports.clone();
        }
        if let Some(approvals) = error.downcast_ref::<ApprovalsError>() {
            return Self::Approvals(Box::new(approvals.clone()));
        }
        Self::Framework(error)
    }

    /// Approvals' error, when it refused the call.
    #[must_use]
    pub fn approvals(&self) -> Option<&ApprovalsError> {
        match self {
            Self::Approvals(error) => Some(error),
            Self::NotAModerator { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// The status an approvals refusal responds with: approvals' own.
fn approvals_status(error: &ReportsError) -> laravel::http::StatusCode {
    match error {
        ReportsError::Approvals(approvals) => laravel::Error::from((**approvals).clone()).status(),
        _ => laravel::http::StatusCode::UNPROCESSABLE_ENTITY,
    }
}

/// The package error as a framework error, unwrapping a framework error it wrapped.
pub(crate) fn framework(error: ReportsError) -> laravel::Error {
    match error {
        ReportsError::Framework(inner) => inner,
        other => laravel::Error::from(other),
    }
}
