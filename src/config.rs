//! The package settings (`REPORTS_*`).

use std::fmt;
use std::str::FromStr;

use approvals_for_rust_laravel::ApprovalRule;
use laravel::config::Section;
use package_toolkit_for_rust_laravel::config::{ConfigError, ensure_one_of};

use crate::enums::Reason;
use crate::keys;

/// The package's settings, read from the environment (the PHP twin's `config/reports.php`).
///
/// Settings the PHP twin keeps in the config file without an env variable read `REPORTS_<KEY>`
/// here; hosts may also change them in code with `config.section_mut::<ReportsConfig>()`. A blank
/// value is not set, so the default applies. Every value is checked when the application is built
/// or boots, so a typo stops it instead of quietly falling back.
// One flag per PHP setting: the twin's config keys, not a state machine.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Section)]
pub struct ReportsConfig {
    /// Run the package migration (`REPORTS_RUN_MIGRATIONS`); off when the host copies it.
    #[env("REPORTS_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The reports table (`REPORTS_TABLE`). Table names are compile-time in Laravel Rust, so only
    /// `reports` is accepted.
    #[env("REPORTS_TABLE", default = "reports")]
    pub table: String,

    /// The key type of the reporter, reported and resolver columns (`REPORTS_KEY_TYPE`): `bigint`,
    /// `uuid` or `ulid`. It must be the type this build stores ([`host_key_type`](crate::host_key_type)):
    /// `uuid` and `ulid` need the `uuid-keys` / `ulid-keys` feature.
    #[env("REPORTS_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// The reports table's own key type (`REPORTS_PRIMARY_KEY_TYPE`): the type this build stores
    /// ([`host_key_type`](crate::host_key_type)), because a moderated report is approvals' subject
    /// and approvals keys its subjects like its approvers (the moderators).
    #[env("REPORTS_PRIMARY_KEY_TYPE", default = "bigint")]
    pub primary_key_type: String,

    /// The reason a report is filed under when none is given (`REPORTS_DEFAULT_REASON`).
    #[env("REPORTS_DEFAULT_REASON", default = "other")]
    pub default_reason: String,

    /// The allowed reason slugs (`REPORTS_REASONS`, a comma list); the [`Reason`] values when
    /// not set.
    #[env("REPORTS_REASONS", default = Reasons::default())]
    pub reasons: Reasons,

    /// Accept any reason slug (`REPORTS_ALLOW_UNKNOWN_REASONS`).
    #[env("REPORTS_ALLOW_UNKNOWN_REASONS", default = false)]
    pub allow_unknown_reasons: bool,

    /// Refuse a second report by the same reporter (or guest identifier) about the same subject
    /// (`REPORTS_PREVENT_DUPLICATES`).
    #[env("REPORTS_PREVENT_DUPLICATES", default = true)]
    pub prevent_duplicates: bool,

    /// Which earlier reports count as duplicates (`REPORTS_DUPLICATE_SCOPE`: `open` or `any`).
    #[env("REPORTS_DUPLICATE_SCOPE", default = DuplicateScope::Open)]
    pub duplicate_scope: DuplicateScope,

    /// Allow only the moves of the status graph (`REPORTS_STRICT_TRANSITIONS`).
    #[env("REPORTS_STRICT_TRANSITIONS", default = true)]
    pub strict_transitions: bool,

    /// The open-report count that fires `ReportThresholdReached` (`REPORTS_THRESHOLD`; not set or
    /// `0` = disabled).
    #[env("REPORTS_THRESHOLD", default = Count(None))]
    pub threshold: Count,

    /// The default prune window in days (`REPORTS_PRUNE_AFTER_DAYS`; not set = a prune needs
    /// its own window).
    #[env("REPORTS_PRUNE_AFTER_DAYS", default = Count(None))]
    pub prune_after_days: Count,

    /// The approval rule a moderation request opens with (`REPORTS_MODERATION_DEFAULT_RULE`:
    /// `unanimous`, `quorum`, `any` or `weighted`).
    #[env("REPORTS_MODERATION_DEFAULT_RULE", default = ModerationRule(ApprovalRule::Unanimous))]
    pub moderation_default_rule: ModerationRule,

    /// The approval count of the quorum rule (`REPORTS_MODERATION_DEFAULT_QUORUM`, at least 1;
    /// not set = every moderator).
    #[env("REPORTS_MODERATION_DEFAULT_QUORUM", default = Count(None))]
    pub moderation_default_quorum: Count,
}

impl ReportsConfig {
    /// The settings of the running application.
    ///
    /// # Errors
    ///
    /// [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication) outside a running
    /// application (never a panic).
    pub fn current() -> laravel::Result<Self> {
        package_toolkit_for_rust_laravel::app::ensure_running("ReportsConfig::current()")?;
        Ok(laravel::config().section::<Self>().clone())
    }

    /// Checks the settings together, as the PHP twin's strict readers do one by one.
    ///
    /// # Errors
    ///
    /// The first problem: a table other than `reports`, a key type other than the one this build
    /// stores, a primary key type other than `bigint`, or a default quorum of zero.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !matches!(self.table.trim(), "" | "reports") {
            return Err(ConfigError::invalid(
                "reports.table",
                &self.table,
                "expected reports (table names are fixed at compile time in Laravel Rust)",
            ));
        }
        let key_type = or_bigint(&self.key_type).to_ascii_lowercase();
        ensure_one_of("reports.key_type", &key_type, &["bigint", "uuid", "ulid"])?;
        if key_type != keys::host_key_type() {
            return Err(ConfigError::invalid(
                "reports.key_type",
                &self.key_type,
                format!(
                    "expected {}, the type this build stores (enable the `uuid-keys` or `ulid-keys` feature for another)",
                    keys::host_key_type()
                ),
            ));
        }
        let primary_key_type = or_bigint(&self.primary_key_type).to_ascii_lowercase();
        ensure_one_of(
            "reports.primary_key_type",
            &primary_key_type,
            &["bigint", "uuid", "ulid"],
        )?;
        if primary_key_type != keys::host_key_type() {
            return Err(ConfigError::invalid(
                "reports.primary_key_type",
                &self.primary_key_type,
                format!(
                    "expected {}, the type this build stores: a moderated report is approvals' subject, keyed like its moderators",
                    keys::host_key_type()
                ),
            ));
        }
        if self.moderation_default_quorum.0 == Some(0) {
            return Err(ConfigError::invalid(
                "reports.moderation.default_quorum",
                0,
                "expected a whole number of at least 1",
            ));
        }
        Ok(())
    }

    /// The reason used when none is given; blank reads as `other`.
    pub fn default_reason(&self) -> &str {
        match self.default_reason.trim() {
            "" => Reason::Other.as_str(),
            _ => &self.default_reason,
        }
    }

    /// The open-report count that fires the threshold event; `None` when disabled (not set or 0).
    pub fn threshold(&self) -> Option<u64> {
        self.threshold.0.filter(|threshold| *threshold > 0)
    }
}

fn or_bigint(value: &str) -> &str {
    match value.trim() {
        "" => "bigint",
        value => value,
    }
}

/// The allowed reason slugs, in order. Never empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reasons(pub Vec<String>);

impl Reasons {
    /// Whether `slug` is listed.
    pub fn contains(&self, slug: &str) -> bool {
        self.0.iter().any(|allowed| allowed == slug)
    }
}

impl Default for Reasons {
    /// Every [`Reason`] value, as the PHP twin's absent or blank setting.
    fn default() -> Self {
        Self(Reason::ALL.iter().map(|reason| reason.as_str().to_owned()).collect())
    }
}

impl FromStr for Reasons {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        // Not set: the Reason values, as the PHP twin's absent or blank setting.
        if value.trim().is_empty() {
            return Ok(Self::default());
        }
        let mut slugs = Vec::new();
        for slug in value.split(',') {
            let slug = slug.trim();
            if slug.is_empty() {
                return Err(format!("expected a non-empty list of reason slugs, got [{value}]"));
            }
            slugs.push(slug.to_owned());
        }
        Ok(Self(slugs))
    }
}

impl fmt::Display for Reasons {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0.join(","))
    }
}

/// Which earlier reports a new filing is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DuplicateScope {
    /// Only the open ones (pending or in review).
    #[default]
    Open,
    /// Every report ever filed.
    Any,
}

impl FromStr for DuplicateScope {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "" | "open" => Ok(Self::Open),
            "any" => Ok(Self::Any),
            other => Err(format!("expected one of [open, any], got [{other}]")),
        }
    }
}

impl fmt::Display for DuplicateScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Open => "open",
            Self::Any => "any",
        })
    }
}

/// An optional whole number (0 or more); blank is not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Count(pub Option<u64>);

impl FromStr for Count {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(Self(None));
        }
        // Digits only: `+2`, `2.0` and `-1` are not whole numbers here, as in the PHP twin.
        if !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(format!("expected a whole number (0 or more), got [{value}]"));
        }
        value
            .parse()
            .map(|count| Self(Some(count)))
            .map_err(|_| format!("expected a whole number (0 or more), got [{value}]"))
    }
}

impl fmt::Display for Count {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(count) => write!(formatter, "{count}"),
            None => Ok(()),
        }
    }
}

/// The approval rule a moderation request opens with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModerationRule(pub ApprovalRule);

impl FromStr for ModerationRule {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let rule = match value.trim() {
            "" | "unanimous" => ApprovalRule::Unanimous,
            "quorum" => ApprovalRule::Quorum,
            "any" => ApprovalRule::Any,
            "weighted" => ApprovalRule::Weighted,
            other => {
                return Err(format!(
                    "expected one of [unanimous, quorum, any, weighted], got [{other}]"
                ));
            }
        };
        Ok(Self(rule))
    }
}

impl fmt::Display for ModerationRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.as_str())
    }
}
