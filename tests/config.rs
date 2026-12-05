//! The settings: defaults, blanks, and the values that stop the application.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use approvals_for_rust_laravel::ApprovalRule;
use laravel::testing::prelude::*;
use reports_for_rust_laravel::{DuplicateScope, ReportsConfig};

fn blanks() -> Application {
    common::create_with(&[
        ("REPORTS_TABLE", ""),
        ("REPORTS_KEY_TYPE", ""),
        ("REPORTS_PRIMARY_KEY_TYPE", " "),
        ("REPORTS_DEFAULT_REASON", ""),
        ("REPORTS_REASONS", ""),
        ("REPORTS_DUPLICATE_SCOPE", ""),
        ("REPORTS_THRESHOLD", ""),
        ("REPORTS_PRUNE_AFTER_DAYS", ""),
        ("REPORTS_MODERATION_DEFAULT_RULE", ""),
        ("REPORTS_MODERATION_DEFAULT_QUORUM", ""),
    ])
}

fn without_migrations() -> Application {
    common::create_with(&[("REPORTS_RUN_MIGRATIONS", "false")])
}

#[laravel::test(app = common::create)]
async fn the_defaults_match_the_php_twin(app: Application) -> laravel::Result<()> {
    app.boot().await?;
    let config = ReportsConfig::current()?;
    assert!(config.run_migrations);
    assert_eq!(config.table, "reports");
    assert_eq!(config.default_reason(), "other");
    assert_eq!(
        config.reasons.0,
        [
            "spam",
            "abuse",
            "harassment",
            "inappropriate",
            "misinformation",
            "other"
        ]
    );
    assert!(!config.allow_unknown_reasons);
    assert!(config.prevent_duplicates);
    assert_eq!(config.duplicate_scope, DuplicateScope::Open);
    assert!(config.strict_transitions);
    assert_eq!(config.threshold(), None);
    assert_eq!(config.prune_after_days.0, None);
    assert_eq!(config.moderation_default_rule.0, ApprovalRule::Unanimous);
    assert_eq!(config.moderation_default_quorum.0, None);
    assert!(config.validate().is_ok());
    Ok(())
}

#[laravel::test(app = blanks)]
async fn blank_settings_read_as_not_set(app: Application) -> laravel::Result<()> {
    app.boot().await?;
    let config = ReportsConfig::current()?;
    assert_eq!(config.default_reason(), "other");
    assert_eq!(config.reasons.0.len(), 6);
    assert_eq!(config.duplicate_scope, DuplicateScope::Open);
    assert_eq!(config.threshold(), None);
    assert_eq!(config.moderation_default_rule.0, ApprovalRule::Unanimous);
    assert!(config.validate().is_ok());
    assert_eq!(config.duplicate_scope.to_string(), "open");
    assert_eq!(config.moderation_default_rule.to_string(), "unanimous");
    assert_eq!(config.threshold.to_string(), "");
    assert_eq!(
        config.reasons.to_string(),
        "spam,abuse,harassment,inappropriate,misinformation,other"
    );
    Ok(())
}

#[laravel::test(app = without_migrations)]
async fn the_migration_can_be_switched_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert!(reports_for_rust_laravel::Report::query().count().await.is_err());
    Ok(())
}

fn boot(envs: &[(&str, &str)]) {
    let _ = common::configure_with(common::provider(), envs).create();
}

#[test]
#[should_panic(expected = "REPORTS_DUPLICATE_SCOPE")]
fn a_duplicate_scope_typo_stops_the_app() {
    boot(&[("REPORTS_DUPLICATE_SCOPE", "sometimes")]);
}

#[test]
#[should_panic(expected = "REPORTS_PREVENT_DUPLICATES")]
fn a_switch_typo_stops_the_app() {
    boot(&[("REPORTS_PREVENT_DUPLICATES", "maybe")]);
}

#[test]
#[should_panic(expected = "REPORTS_THRESHOLD")]
fn a_threshold_that_is_not_a_whole_number_stops_the_app() {
    boot(&[("REPORTS_THRESHOLD", "2.5")]);
}

#[test]
#[should_panic(expected = "REPORTS_PRUNE_AFTER_DAYS")]
fn a_negative_prune_window_stops_the_app() {
    boot(&[("REPORTS_PRUNE_AFTER_DAYS", "-1")]);
}

#[test]
#[should_panic(expected = "REPORTS_REASONS")]
fn a_reason_list_with_a_blank_entry_stops_the_app() {
    boot(&[("REPORTS_REASONS", "spam,,abuse")]);
}

#[test]
#[should_panic(expected = "REPORTS_MODERATION_DEFAULT_RULE")]
fn an_unknown_default_rule_stops_the_app() {
    boot(&[("REPORTS_MODERATION_DEFAULT_RULE", "majority")]);
}

#[laravel::test]
async fn an_inconsistent_setting_stops_the_boot() {
    common::create().boot().await.unwrap_or_else(|error| panic!("{error}"));
    for (key, value, named) in [
        (
            "REPORTS_MODERATION_DEFAULT_QUORUM",
            "0",
            "reports.moderation.default_quorum",
        ),
        ("REPORTS_TABLE", "complaints", "reports.table"),
        ("REPORTS_KEY_TYPE", "uuid", "reports.key_type"),
        ("REPORTS_PRIMARY_KEY_TYPE", "ulid", "reports.primary_key_type"),
    ] {
        let error = common::configure_with(common::provider(), &[(key, value)])
            .create()
            .boot()
            .await
            .err()
            .map_or_default(|error| error.to_string());
        assert!(error.contains(named), "{key}={value}: {error}");
    }
}

#[laravel::test]
async fn the_boot_refuses_an_app_without_the_approvals_provider() {
    let error = testing_for_rust_laravel::app::configure(common::DIR, common::provider())
        .with_envs([("DB_CONNECTION", "sqlite"), ("DATABASE_URL", "sqlite::memory:")])
        .create()
        .boot()
        .await
        .err()
        .map_or_default(|error| error.to_string());
    assert!(error.contains("ApprovalsServiceProvider"), "{error}");
}

#[test]
fn the_code_defaults_match_the_environment_defaults() {
    use reports_for_rust_laravel::{Count, DuplicateScope, ModerationRule, Reasons};
    assert_eq!(Reasons::default(), "".parse::<Reasons>().unwrap());
    assert_eq!(DuplicateScope::default(), DuplicateScope::Open);
    assert_eq!(Count::default(), Count(None));
    assert_eq!(ModerationRule::default(), "".parse::<ModerationRule>().unwrap());
}
