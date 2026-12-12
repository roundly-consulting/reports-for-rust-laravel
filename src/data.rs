//! The inputs and outputs of the API (the PHP twin's DTOs and builders' state).

use approvals_for_rust_laravel::ApprovalRule;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::Serialize;

use crate::models::Report;

/// A report to file (the PHP `CreateReportData`): about a subject, by a reporter, a guest
/// identifier, or nobody.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReport {
    /// What it is about.
    pub subject: ModelRef,
    /// The reason slug; `REPORTS_DEFAULT_REASON` when `None`.
    pub reason: Option<String>,
    /// Who files it; `None` for a guest or anonymous report.
    pub reporter: Option<ModelRef>,
    /// What the reporter writes.
    pub description: Option<String>,
    /// A hashed IP or email that dedupes a guest's reports.
    pub guest_identifier: Option<String>,
}

impl NewReport {
    /// An anonymous report about `subject`, under the default reason.
    #[must_use]
    pub fn about(subject: ModelRef) -> Self {
        Self {
            subject,
            reason: None,
            reporter: None,
            description: None,
            guest_identifier: None,
        }
    }

    /// Filed by `reporter` (clears a guest identifier).
    #[must_use]
    pub fn by(mut self, reporter: ModelRef) -> Self {
        self.reporter = Some(reporter);
        self.guest_identifier = None;
        self
    }

    /// Filed by a guest known by `identifier` (clears a reporter).
    #[must_use]
    pub fn as_guest(mut self, identifier: impl Into<String>) -> Self {
        self.guest_identifier = Some(identifier.into());
        self.reporter = None;
        self
    }

    /// Filed under `reason`: a [`Reason`](crate::Reason) or a configured slug.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// With the reporter's description.
    #[must_use]
    pub fn because(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// A decision on a report (the PHP `ResolveReportData`): who decides and why. Both are optional:
/// a system decision has no resolver.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    /// Who decides.
    pub resolver: Option<ModelRef>,
    /// Why.
    pub note: Option<String>,
}

impl Decision {
    /// A system decision without a note.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Made by `resolver`.
    #[must_use]
    pub fn by(mut self, resolver: ModelRef) -> Self {
        self.resolver = Some(resolver);
        self
    }

    /// With `note`.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// Multi-moderator sign-off to open on a report (the PHP `PendingModeration`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moderation {
    /// The report's key.
    pub report: crate::ReportId,
    /// The moderators whose sign-off it requires.
    pub moderators: Vec<ModelRef>,
    /// The rule; `REPORTS_MODERATION_DEFAULT_RULE` when `None`.
    pub rule: Option<ApprovalRule>,
    /// The quorum; `REPORTS_MODERATION_DEFAULT_QUORUM` when `None`.
    pub quorum: Option<i64>,
}

impl Moderation {
    /// Moderation of `report`, with no moderators yet.
    #[must_use]
    pub fn of(report: &Report) -> Self {
        Self {
            report: report.id,
            moderators: Vec::new(),
            rule: None,
            quorum: None,
        }
    }

    /// The moderators whose sign-off the report requires.
    #[must_use]
    pub fn requiring(mut self, moderators: impl IntoIterator<Item = ModelRef>) -> Self {
        self.moderators = moderators.into_iter().collect();
        self
    }

    /// The approval rule.
    #[must_use]
    pub fn rule(mut self, rule: ApprovalRule) -> Self {
        self.rule = Some(rule);
        self
    }

    /// The approval count of the quorum rule.
    #[must_use]
    pub fn quorum(mut self, quorum: i64) -> Self {
        self.quorum = Some(quorum);
        self
    }
}

/// A prune of old terminal reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Prune {
    /// The age cutoff in days; `REPORTS_PRUNE_AFTER_DAYS` when `None`.
    pub days: Option<u64>,
    /// Delete permanently instead of soft-deleting.
    pub force: bool,
}

impl Prune {
    /// Terminal reports created more than `days` days ago.
    #[must_use]
    pub fn older_than(days: u64) -> Self {
        Self {
            days: Some(days),
            force: false,
        }
    }

    /// Terminal reports older than `REPORTS_PRUNE_AFTER_DAYS`.
    #[must_use]
    pub fn configured() -> Self {
        Self::default()
    }

    /// Delete them permanently.
    #[must_use]
    pub fn force(mut self) -> Self {
        self.force = true;
        self
    }
}

/// An allowed reason and its label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReasonOption {
    /// The slug.
    pub slug: String,
    /// Its human-friendly label (the slug itself for a custom reason).
    pub label: String,
}

/// A subject and its open report count (a `reports:recount` row).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubjectCount {
    /// The subject.
    pub subject: ModelRef,
    /// Its open reports.
    pub open_reports: u64,
}
