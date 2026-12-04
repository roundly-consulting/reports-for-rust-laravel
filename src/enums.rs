//! The package's closed sets, with the PHP twin's values.

use enums_for_rust_laravel::Helpers;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// Where a report is in its lifecycle. Labels come from `enums-for-rust-laravel` (`In Review`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Filed, not looked at yet.
    #[default]
    Pending,
    /// A moderator is looking at it.
    InReview,
    /// Acted on.
    Resolved,
    /// Looked at, no violation.
    Rejected,
    /// Closed out after it was resolved.
    Closed,
}

impl Status {
    /// Every status, in declaration order.
    pub const ALL: [Self; 5] = [
        Self::Pending,
        Self::InReview,
        Self::Resolved,
        Self::Rejected,
        Self::Closed,
    ];

    /// The open statuses: pending and in review.
    pub const OPEN: [Self; 2] = [Self::Pending, Self::InReview];

    /// The terminal statuses: resolved, rejected and closed.
    pub const TERMINAL: [Self; 3] = [Self::Resolved, Self::Rejected, Self::Closed];

    /// The stored value (`pending`, `in_review`, …).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InReview => "in_review",
            Self::Resolved => "resolved",
            Self::Rejected => "rejected",
            Self::Closed => "closed",
        }
    }

    /// The statuses this one may move to, in the PHP twin's order.
    #[must_use]
    pub const fn allowed_transitions(self) -> &'static [Self] {
        match self {
            Self::Pending => &[Self::InReview, Self::Resolved, Self::Rejected],
            Self::InReview => &[Self::Resolved, Self::Rejected, Self::Pending],
            Self::Resolved => &[Self::Closed, Self::Pending],
            Self::Rejected | Self::Closed => &[Self::Pending],
        }
    }

    /// Whether the graph allows moving from this status to `to`.
    #[must_use]
    pub fn can_transition_to(self, to: Self) -> bool {
        self.allowed_transitions().contains(&to)
    }

    /// Whether it is settled: resolved, rejected or closed.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Resolved | Self::Rejected | Self::Closed)
    }

    /// Whether it is still open: pending or in review.
    #[must_use]
    pub const fn is_open(self) -> bool {
        !self.is_terminal()
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The reasons the package ships. `REPORTS_REASONS` may list other slugs too, so a report stores
/// its reason as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Spam.
    Spam,
    /// Abuse.
    Abuse,
    /// Harassment.
    Harassment,
    /// Inappropriate content.
    Inappropriate,
    /// Misinformation.
    Misinformation,
    /// Anything else.
    Other,
}

impl Reason {
    /// Every reason, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::Spam,
        Self::Abuse,
        Self::Harassment,
        Self::Inappropriate,
        Self::Misinformation,
        Self::Other,
    ];

    /// The slug (`spam`, `abuse`, …).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Spam => "spam",
            Self::Abuse => "abuse",
            Self::Harassment => "harassment",
            Self::Inappropriate => "inappropriate",
            Self::Misinformation => "misinformation",
            Self::Other => "other",
        }
    }

    /// The reason with the slug `slug`.
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.as_str() == slug)
    }
}

impl std::fmt::Display for Reason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<Reason> for String {
    fn from(reason: Reason) -> Self {
        reason.as_str().to_owned()
    }
}
