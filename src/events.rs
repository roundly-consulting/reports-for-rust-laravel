//! The package's events, with the PHP twin's names and fields. Each runs its listeners where it
//! is dispatched, as PHP's synchronous events do: the status events after the action's own
//! transaction commits, `ReportCreated` when the row is inserted.

use laravel::event::Event;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::enums::Status;
use crate::models::Report;

/// A report was filed (any insert, factories included).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReportCreated {
    /// The report.
    pub report: Report,
}

/// A report was resolved (directly, or by its moderators' sign-off).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReportResolved {
    /// The report.
    pub report: Report,
}

/// A report was rejected (directly, or by its moderators).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReportRejected {
    /// The report.
    pub report: Report,
}

/// A report moved from one status to another.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReportStatusChanged {
    /// The report, on its new status.
    pub report: Report,
    /// The status it left.
    pub status_before: Status,
    /// The status it is on now.
    pub status_now: Status,
}

/// A filing brought its subject's open report count to exactly `REPORTS_THRESHOLD`. Fires once
/// per crossing: again only after the count dropped below it and climbed back.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ReportThresholdReached {
    /// The reported subject.
    pub subject: ModelRef,
    /// Its open report count.
    pub count: u64,
    /// The configured threshold.
    pub threshold: u64,
}
