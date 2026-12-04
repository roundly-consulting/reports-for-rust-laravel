//! The reason allowlist (the PHP `ReasonRegistry`).

use enums_for_rust_laravel::Helpers;

use crate::config::ReportsConfig;
use crate::data::ReasonOption;
use crate::enums::Reason;

/// The allowed reason slugs, in order.
pub(crate) fn all(config: &ReportsConfig) -> Vec<String> {
    config.reasons.0.clone()
}

/// Whether a report may be filed under `slug` (always, with `REPORTS_ALLOW_UNKNOWN_REASONS`).
pub(crate) fn is_allowed(config: &ReportsConfig, slug: &str) -> bool {
    config.allow_unknown_reasons || config.reasons.contains(slug)
}

/// The label of `slug`: a [`Reason`]'s label, otherwise the slug itself.
pub(crate) fn label(slug: &str) -> String {
    Reason::from_slug(slug).map_or_else(|| slug.to_owned(), |reason| reason.label())
}

/// The allowed reasons with their labels.
pub(crate) fn options(config: &ReportsConfig) -> Vec<ReasonOption> {
    all(config)
        .into_iter()
        .map(|slug| ReasonOption {
            label: label(&slug),
            slug,
        })
        .collect()
}
