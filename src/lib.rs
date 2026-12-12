//! # Reports for Laravel Rust
//!
//! Content reports for your models: users (or guests) file reports about posts, comments or any
//! other model; moderators review, resolve, reject and close them through a guarded status
//! lifecycle, alone or as a multi-moderator sign-off on the approvals engine. Duplicate filings
//! are refused, a threshold event fires when a subject collects too many open reports, and old
//! settled reports are pruned. The Rust twin of `reports-for-laravel`: same table, same rules,
//! same messages.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`reports()`], [`report()`] and [`moderate()`]: the facade stand-ins, resolving the
//!   [`ReportsApi`] contract from the container (a test can swap in [`ReportsFake`]);
//! - [`ReportsManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Host models opt in with one line each, [`GivesReports`] for reporters and [`HasReports`] for
//! subjects; [`scopes`] puts report counts into the host's own queries.
//!
//! ```ignore
//! providers.add(ApprovalsServiceProvider::new());
//! providers.add(ReportsServiceProvider::new().reportable::<Post>().reporter::<User>());
//!
//! impl GivesReports for User {}
//! impl HasReports for Post {}
//!
//! let report = ada.report(&ModelRef::of(&post)).reason(Reason::Spam).create().await?;
//! reports().await?.resolve(&report, Decision::new().by(ModelRef::of(&moderator))).await?;
//! ```

pub mod actions;
/// The `reports:*` console commands.
pub mod commands;
mod config;
mod contract;
pub mod data;
mod enums;
mod error;
pub mod events;
mod fake;
mod helper;
mod keys;
/// The listener that settles moderated reports.
pub mod listeners;
mod manager;
mod models;
mod provider;
pub mod scopes;
mod support;
mod traits;

pub use config::{Count, DuplicateScope, ModerationRule, Reasons, ReportsConfig};
pub use contract::ReportsApi;
pub use data::{Decision, Moderation, NewReport, Prune, ReasonOption, SubjectCount};
pub use enums::{Reason, Status};
pub use error::ReportsError;
pub use fake::{RecordedDecision, RecordedReport, RecordedStatusChange, ReportsFake};
pub use helper::{PendingModeration, PendingReport, ReporterFirst, moderate, report, report_from, reports};
pub use keys::{HostKey, ReportId, host_key_type};
pub use manager::ReportsManager;
pub use models::{Report, ReportFactory};
pub use provider::ReportsServiceProvider;
pub use traits::{GivesReports, HasReports};

// Hosts pass host models (`ModelRef`), implement the contract (`async_trait`) and read the enum
// labels (`Helpers`) without adding the toolkit or the enums crate themselves.
pub use enums_for_rust_laravel::Helpers;
pub use package_toolkit_for_rust_laravel::async_trait;
pub use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
