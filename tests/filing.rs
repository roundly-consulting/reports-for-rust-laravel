//! Filing reports: reasons, duplicates, guests and the filing guard.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::event;
use laravel::model::Model;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::events::ReportCreated;
use reports_for_rust_laravel::{
    Decision, GivesReports, NewReport, Reason, Report, ReportsError, Status, report, reports,
};

use common::{Post, User};

fn with_spam_default() -> Application {
    common::create_with(&[("REPORTS_DEFAULT_REASON", "spam")])
}

fn with_custom_reasons() -> Application {
    common::create_with(&[("REPORTS_REASONS", "spam, scam")])
}

fn with_unknown_reasons() -> Application {
    common::create_with(&[("REPORTS_ALLOW_UNKNOWN_REASONS", "true")])
}

fn with_any_scope() -> Application {
    common::create_with(&[("REPORTS_DUPLICATE_SCOPE", "any")])
}

fn without_prevention() -> Application {
    common::create_with(&[("REPORTS_PREVENT_DUPLICATES", "false")])
}

#[laravel::test(app = common::create)]
async fn a_report_is_filed_pending_with_its_fields(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;
    let events = event::fake().only::<ReportCreated>();

    let filed = reports()
        .await?
        .create(
            NewReport::about(common::r(&post))
                .by(common::r(&ada))
                .reason(Reason::Abuse)
                .because("Rude."),
        )
        .await?;

    assert_eq!(filed.status, Status::Pending);
    assert_eq!(filed.reason, "abuse");
    assert_eq!(filed.description.as_deref(), Some("Rude."));
    assert_eq!(filed.reporter(), Some(common::r(&ada)));
    assert_eq!(filed.reported(), Some(common::r(&post)));
    assert_eq!(filed.resolved_by(), None);
    events.assert_dispatched_where::<ReportCreated>(|created| created.report.id == filed.id);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_default_reason_applies_when_none_is_given(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    let filed = report(common::r(&post)).create().await?;
    assert_eq!(filed.reason, "other");
    Ok(())
}

#[laravel::test(app = with_spam_default)]
async fn the_configured_default_reason_applies(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    assert_eq!(report(common::r(&post)).create().await?.reason, "spam");
    assert_eq!(reports().await?.default_reason()?, "spam");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_unknown_reason_is_refused_without_writing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    let error = report(common::r(&post)).reason("angry").create().await.unwrap_err();
    assert!(matches!(error, ReportsError::UnknownReason { ref slug, .. } if slug == "angry"));
    assert_eq!(Report::query().count().await?, 0);
    assert!(!reports().await?.allows_reason("angry")?);
    Ok(())
}

#[laravel::test(app = with_custom_reasons)]
async fn configured_custom_reasons_are_allowed_and_labelled_by_slug(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    assert_eq!(report(common::r(&post)).reason("scam").create().await?.reason, "scam");
    let api = reports().await?;
    let reasons: Vec<(String, String)> = api.reasons()?.into_iter().map(|r| (r.slug, r.label)).collect();
    assert_eq!(
        reasons,
        vec![
            ("spam".to_owned(), "Spam".to_owned()),
            ("scam".to_owned(), "scam".to_owned())
        ]
    );
    assert!(!api.allows_reason("abuse")?);
    let error = report(common::r(&post)).reason("abuse").create().await.unwrap_err();
    assert_eq!(
        error.to_string(),
        "Unknown report reason [abuse]. Allowed reasons: [spam, scam]."
    );
    Ok(())
}

#[laravel::test(app = with_unknown_reasons)]
async fn any_slug_is_allowed_when_unknown_reasons_are_on(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    assert_eq!(report(common::r(&post)).reason("angry").create().await?.reason, "angry");
    assert!(reports().await?.allows_reason("whatever")?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_duplicate_by_the_same_reporter_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;
    let first = ada.report(&common::r(&post)).create().await?;
    let error = ada.report(&common::r(&post)).create().await.unwrap_err();
    assert!(matches!(error, ReportsError::Duplicate { existing } if existing == first.id));
    assert_eq!(Report::query().count().await?, 1);

    // Someone else may still report it.
    let bob = common::user("bob").await?;
    bob.report(&common::r(&post)).create().await?;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_settled_report_may_be_filed_again_under_the_open_scope(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;
    let first = ada.report(&common::r(&post)).create().await?;
    reports().await?.resolve(&first, Decision::new()).await?;
    ada.report(&common::r(&post)).create().await?;
    assert_eq!(Report::query().count().await?, 2);
    Ok(())
}

#[laravel::test(app = with_any_scope)]
async fn a_settled_report_still_counts_under_the_any_scope(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;
    let first = ada.report(&common::r(&post)).create().await?;
    reports().await?.resolve(&first, Decision::new()).await?;
    let error = ada.report(&common::r(&post)).create().await.unwrap_err();
    assert!(matches!(error, ReportsError::Duplicate { .. }));
    Ok(())
}

#[laravel::test(app = without_prevention)]
async fn duplicates_are_filed_when_prevention_is_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;
    ada.report(&common::r(&post)).create().await?;
    ada.report(&common::r(&post)).create().await?;
    assert_eq!(Report::query().count().await?, 2);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn guests_dedupe_on_their_identifier_and_anonymous_reports_never_do(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    let guest = report(common::r(&post)).as_guest("hash-1").create().await?;
    assert_eq!(guest.reporter(), None);
    assert_eq!(guest.guest_identifier.as_deref(), Some("hash-1"));
    let error = report(common::r(&post)).as_guest("hash-1").create().await.unwrap_err();
    assert!(matches!(error, ReportsError::Duplicate { .. }));
    report(common::r(&post)).as_guest("hash-2").create().await?;

    report(common::r(&post)).create().await?;
    report(common::r(&post)).create().await?;
    assert_eq!(Report::query().count().await?, 4);

    // A user's report doesn't clash with a guest's.
    let ada = common::user("ada").await?;
    ada.report(&common::r(&post)).create().await?;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_missing_registered_subject_or_reporter_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;
    let missing_post = ModelRef::new(Post::META.morph, post.id + 100);
    let missing_user = ModelRef::new(User::META.morph, ada.id + 100);

    let error = report(missing_post).by(common::r(&ada)).create().await.unwrap_err();
    assert!(matches!(error, ReportsError::UnsavedSubject));
    let error = report(common::r(&post)).by(missing_user).create().await.unwrap_err();
    assert!(matches!(error, ReportsError::UnsavedReporter));
    assert_eq!(Report::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_unregistered_subject_is_filed_unchecked(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let filed = report(ModelRef::new("video", 42_i64))
        .by(ModelRef::new("member", 7_i64))
        .create()
        .await?;
    assert_eq!(filed.reported(), Some(ModelRef::new("video", 42_i64)));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_string_key_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let error = report(ModelRef::new("video", "abc")).create().await.unwrap_err();
    assert!(matches!(error, ReportsError::UnsupportedKey(_)));
    assert_eq!(
        error.to_string(),
        "Only integer model keys are supported, [video#abc] given."
    );
    let api = reports().await?;
    assert!(api.reports_about(&ModelRef::new("video", "abc"), None).await.is_err());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_integer_key_is_read_only_in_its_canonical_spelling(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    let ada = common::user("ada").await?;
    // `"5"` names row 5, as PHP's `(string) (int) $key === $key`.
    let filed = report(ModelRef::new("PostTestModel", post.id.to_string()))
        .by(ModelRef::new("UserTestModel", ada.id.to_string()))
        .create()
        .await?;
    assert_eq!(filed.reported(), Some(common::r(&post)));
    assert_eq!(filed.reporter(), Some(common::r(&ada)));
    let api = reports().await?;
    assert_eq!(
        api.report_count(&ModelRef::new("PostTestModel", post.id.to_string()), None)
            .await?,
        1
    );
    // `"05"`, `"+5"` and `" 5"` never alias it.
    for spelling in [
        format!("0{}", post.id),
        format!("+{}", post.id),
        format!(" {}", post.id),
    ] {
        let subject = ModelRef::new("PostTestModel", spelling.clone());
        let error = report(subject.clone()).create().await.unwrap_err();
        assert!(
            matches!(error, ReportsError::UnsupportedKey(_)),
            "{spelling}: {error:?}"
        );
        assert!(api.report_count(&subject, None).await.is_err(), "{spelling}");
        assert!(
            Report::query().filter(Report::about(&subject)).get().await?.is_empty(),
            "{spelling}"
        );
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_pending_report_builder_exposes_its_input(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    let other = common::post("q").await?;
    let ada = common::user("ada").await?;
    let pending = report(common::r(&post))
        .about(common::r(&other))
        .as_guest("g")
        .by(common::r(&ada))
        .reason(Reason::Misinformation)
        .because("Wrong.");
    let input = pending.input();
    assert_eq!(input.subject, common::r(&other));
    assert_eq!(input.reporter, Some(common::r(&ada)));
    assert_eq!(input.guest_identifier, None);
    assert_eq!(input.reason.as_deref(), Some("misinformation"));
    assert_eq!(pending.create().await?.reported(), Some(common::r(&other)));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn files_a_report_reporter_first(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;

    let filed = reports_for_rust_laravel::report_from(common::r(&ada))
        .about(common::r(&post))
        .reason("spam")
        .create()
        .await?;

    assert_eq!(filed.reporter_id, Some(ada.id));
    assert_eq!(filed.reported_id, Some(post.id));
    assert_eq!(filed.reason, "spam");
    Ok(())
}

fn with_threshold_one() -> Application {
    common::create_with(&[("REPORTS_THRESHOLD", "1")])
}

/// A subject named by a text key reaches threshold listeners with its stored key, as
/// `report.reported()` and `open_counts()` give it: the same reference, spelled the same on the wire.
#[laravel::test(app = with_threshold_one)]
async fn the_threshold_event_names_the_subject_as_stored(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("hello").await?;
    let events = event::fake().only::<reports_for_rust_laravel::events::ReportThresholdReached>();

    reports()
        .await?
        .create(NewReport::about(ModelRef::new("PostTestModel", post.id.to_string())))
        .await?;

    let dispatched = events.dispatched::<reports_for_rust_laravel::events::ReportThresholdReached>();
    assert_eq!(dispatched.len(), 1);
    assert_eq!(
        serde_json::to_value(&dispatched[0].subject)?,
        serde_json::to_value(ModelRef::of(&post))?
    );
    Ok(())
}
