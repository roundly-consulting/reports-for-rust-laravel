//! Multi-moderator sign-off on the approvals engine.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use approvals_for_rust_laravel::events::ApprovalRequestResolved;
use approvals_for_rust_laravel::{ApprovalRule, ApprovalStatus, ApprovalsError, Close, Delegate, Reject, approvals};
use laravel::event;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::events::{ReportRejected, ReportResolved};
use reports_for_rust_laravel::listeners::sync_report_status_from_approval;
use reports_for_rust_laravel::{Decision, GivesReports, Moderation, Report, ReportsError, Status, moderate, reports};

use common::User;

fn lenient() -> Application {
    common::create_with(&[("REPORTS_STRICT_TRANSITIONS", "false")])
}

fn quorum_by_default() -> Application {
    common::create_with(&[
        ("REPORTS_MODERATION_DEFAULT_RULE", "quorum"),
        ("REPORTS_MODERATION_DEFAULT_QUORUM", "1"),
    ])
}

struct Scene {
    alice: User,
    bob: User,
    mallory: User,
    report: Report,
}

async fn scene() -> laravel::Result<Scene> {
    let reporter = common::user("reporter").await?;
    let post = common::post("p").await?;
    Ok(Scene {
        alice: common::user("alice").await?,
        bob: common::user("bob").await?,
        mallory: common::user("mallory").await?,
        report: reporter.report(&common::r(&post)).create().await?,
    })
}

fn by(user: &User) -> Decision {
    Decision::new().by(common::r(user))
}

async fn stored(report: &Report) -> laravel::Result<Report> {
    Ok(Report::query().find(report.id).await?.unwrap())
}

#[laravel::test(app = common::create)]
async fn a_unanimous_moderation_holds_the_report_until_everyone_agrees(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<ReportResolved>();
    let s = scene().await?;
    let request = moderate(&s.report)
        .requiring([common::r(&s.alice), common::r(&s.bob)])
        .open()
        .await?;
    assert_eq!(request.rule, ApprovalRule::Unanimous);
    assert_eq!(request.subject_type.as_deref(), Some("report"));
    assert!(s.report.is_under_moderation().await?);

    let after_alice = reports().await?.resolve(&s.report, by(&s.alice).note("ok")).await?;
    assert_eq!(after_alice.status, Status::Pending);
    events.assert_not_dispatched::<ReportResolved>();

    let after_bob = reports().await?.resolve(&s.report, by(&s.bob).note("agreed")).await?;
    assert_eq!(after_bob.status, Status::Resolved);
    assert_eq!(after_bob.resolved_by(), Some(common::r(&s.bob)));
    assert_eq!(after_bob.resolution_note.as_deref(), Some("agreed"));
    assert!(!after_bob.is_under_moderation().await?);
    events.assert_dispatched_times::<ReportResolved>(1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_moderator_rejection_rejects_the_report(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<ReportRejected>();
    let s = scene().await?;
    moderate(&s.report)
        .requiring([common::r(&s.alice), common::r(&s.bob)])
        .open()
        .await?;
    let rejected = reports().await?.reject(&s.report, by(&s.alice).note("fine")).await?;
    assert_eq!(rejected.status, Status::Rejected);
    assert_eq!(rejected.resolved_by(), Some(common::r(&s.alice)));
    assert_eq!(rejected.resolution_note.as_deref(), Some("fine"));
    events.assert_dispatched_times::<ReportRejected>(1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn outsiders_and_system_decisions_are_refused_while_moderation_is_open(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let s = scene().await?;
    moderate(&s.report)
        .requiring([common::r(&s.alice), common::r(&s.bob)])
        .open()
        .await?;
    let api = reports().await?;

    let error = api.resolve(&s.report, by(&s.mallory)).await.unwrap_err();
    assert!(matches!(error, ReportsError::NotAModerator { report, .. } if report == s.report.id));
    assert!(error.approvals().is_some());
    assert_eq!(
        error.to_string(),
        format!(
            "The actor [UserTestModel#{}] is not a moderator of report [{}], which is under moderation.",
            s.mallory.id, s.report.id
        )
    );
    assert!(matches!(
        api.reject(&s.report, by(&s.mallory)).await.unwrap_err(),
        ReportsError::NotAModerator { .. }
    ));
    assert!(matches!(
        api.resolve(&s.report, Decision::new()).await.unwrap_err(),
        ReportsError::ModeratorRequired { .. }
    ));
    assert!(matches!(
        api.reject(&s.report, Decision::new()).await.unwrap_err(),
        ReportsError::ModeratorRequired { .. }
    ));
    assert!(matches!(
        api.change_status(&s.report, Status::Rejected).await.unwrap_err(),
        ReportsError::ModeratorRequired { .. }
    ));
    // Moving between the open statuses is still allowed.
    assert_eq!(api.review(&s.report).await?.status, Status::InReview);
    assert_eq!(stored(&s.report).await?.status, Status::InReview);
    assert!(s.report.is_under_moderation().await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn outsiders_are_refused_under_the_quorum_and_any_rules(app: Application) -> laravel::Result<()> {
    let _ = &app;
    for rule in [ApprovalRule::Quorum, ApprovalRule::Any] {
        let s = scene().await?;
        let mut pending = moderate(&s.report)
            .requiring([common::r(&s.alice), common::r(&s.bob)])
            .rule(rule);
        if rule == ApprovalRule::Quorum {
            pending = pending.quorum(1);
        }
        pending.open().await?;
        let error = reports().await?.resolve(&s.report, by(&s.mallory)).await.unwrap_err();
        assert!(matches!(error, ReportsError::NotAModerator { .. }), "{rule:?}: {error}");
        let settled = reports().await?.resolve(&s.report, by(&s.bob)).await?;
        assert_eq!(settled.status, Status::Resolved, "{rule:?}");
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_delegate_of_a_named_moderator_may_decide(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let s = scene().await?;
    approvals()
        .await?
        .delegate(Delegate::new(common::r(&s.alice), common::r(&s.mallory)))
        .await?;
    moderate(&s.report).requiring([common::r(&s.alice)]).open().await?;
    let settled = reports().await?.resolve(&s.report, by(&s.mallory)).await?;
    assert_eq!(settled.status, Status::Resolved);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_report_settles_directly_again_once_its_request_is_closed(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let s = scene().await?;
    moderate(&s.report).requiring([common::r(&s.alice)]).open().await?;
    approvals().await?.close(Close::new(s.report.model_ref())).await?;
    assert!(!s.report.is_under_moderation().await?);
    // A cancelled request leaves the report alone; anyone settles it directly now.
    assert_eq!(stored(&s.report).await?.status, Status::Pending);
    let settled = reports().await?.resolve(&s.report, Decision::new()).await?;
    assert_eq!(settled.status, Status::Resolved);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn moderation_is_refused_for_settled_already_moderated_or_unmoderated_reports(
    app: Application,
) -> laravel::Result<()> {
    let _ = &app;
    let s = scene().await?;
    let error = moderate(&s.report).open().await.unwrap_err();
    assert!(matches!(error, ReportsError::MissingModerators { .. }));

    moderate(&s.report).requiring([common::r(&s.alice)]).open().await?;
    let error = moderate(&s.report)
        .requiring([common::r(&s.bob)])
        .open()
        .await
        .unwrap_err();
    assert!(matches!(error, ReportsError::ModerationAlreadyOpen { .. }));

    reports().await?.resolve(&s.report, by(&s.alice)).await?;
    // A stale (pending) copy: the stored status decides.
    let error = moderate(&s.report)
        .requiring([common::r(&s.bob)])
        .open()
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ReportsError::ModerationOfSettledReport {
            status: Status::Resolved,
            ..
        }
    ));

    let missing = Moderation {
        report: s.report.id + 1_000,
        moderators: vec![common::r(&s.bob)],
        rule: None,
        quorum: None,
    };
    let error = reports().await?.moderate(missing).await.unwrap_err();
    assert!(matches!(error, ReportsError::MissingReport(_)));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_reopened_report_may_be_moderated_again(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let s = scene().await?;
    moderate(&s.report).requiring([common::r(&s.alice)]).open().await?;
    let resolved = reports().await?.resolve(&s.report, by(&s.alice)).await?;
    let reopened = reports().await?.change_status(&resolved, Status::Pending).await?;
    let in_review = reports().await?.review(&reopened).await?;
    let request = moderate(&in_review).requiring([common::r(&s.bob)]).open().await?;
    assert_eq!(request.status, ApprovalStatus::Pending);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_moderation_its_moderators_could_never_settle_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let s = scene().await?;
    let error = moderate(&s.report)
        .requiring([common::r(&s.alice)])
        .rule(ApprovalRule::Quorum)
        .quorum(3)
        .open()
        .await
        .unwrap_err();
    assert!(
        matches!(
            error.approvals(),
            Some(ApprovalsError::UnreachableThreshold {
                threshold: 3,
                reachable: 1
            })
        ),
        "{error:?}"
    );
    assert!(!s.report.is_under_moderation().await?);
    Ok(())
}

#[laravel::test(app = quorum_by_default)]
async fn the_configured_default_rule_and_quorum_apply(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let s = scene().await?;
    let request = moderate(&s.report)
        .requiring([common::r(&s.alice), common::r(&s.bob)])
        .open()
        .await?;
    assert_eq!(request.rule, ApprovalRule::Quorum);
    assert_eq!(request.quorum, Some(1));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_listener_ignores_cancelled_foreign_and_settled_requests(app: Application) -> laravel::Result<()> {
    let s = scene().await?;
    let request = moderate(&s.report).requiring([common::r(&s.alice)]).open().await?;

    for status in [
        ApprovalStatus::Cancelled,
        ApprovalStatus::Expired,
        ApprovalStatus::Pending,
    ] {
        let mut copy = request.clone();
        copy.status = status;
        app.listener(
            sync_report_status_from_approval,
            ApprovalRequestResolved { request: copy },
        )
        .await?;
    }
    let mut foreign = request.clone();
    foreign.status = ApprovalStatus::Approved;
    foreign.subject_type = Some("PostTestModel".to_owned());
    app.listener(
        sync_report_status_from_approval,
        ApprovalRequestResolved { request: foreign },
    )
    .await?;
    let mut missing = request.clone();
    missing.status = ApprovalStatus::Approved;
    missing.subject_id = Some(s.report.id + 1_000);
    app.listener(
        sync_report_status_from_approval,
        ApprovalRequestResolved { request: missing },
    )
    .await?;
    assert_eq!(stored(&s.report).await?.status, Status::Pending);

    // Approved without a decision: a system resolution.
    let events = event::fake().only::<ReportResolved>();
    let mut approved = request.clone();
    approved.status = ApprovalStatus::Approved;
    app.listener(
        sync_report_status_from_approval,
        ApprovalRequestResolved {
            request: approved.clone(),
        },
    )
    .await?;
    let report = stored(&s.report).await?;
    assert_eq!(report.status, Status::Resolved);
    assert_eq!(report.resolved_by(), None);
    // Idempotent.
    app.listener(
        sync_report_status_from_approval,
        ApprovalRequestResolved { request: approved },
    )
    .await?;
    events.assert_dispatched_times::<ReportResolved>(1);

    // Rejected on a resolved report: the strict graph refuses, the listener leaves it alone.
    let mut rejected = request.clone();
    rejected.status = ApprovalStatus::Rejected;
    app.listener(
        sync_report_status_from_approval,
        ApprovalRequestResolved { request: rejected },
    )
    .await?;
    assert_eq!(stored(&s.report).await?.status, Status::Resolved);
    Ok(())
}

#[laravel::test(app = lenient)]
async fn the_listener_applies_any_move_when_strict_transitions_are_off(app: Application) -> laravel::Result<()> {
    let s = scene().await?;
    let request = moderate(&s.report).requiring([common::r(&s.alice)]).open().await?;
    reports().await?.resolve(&s.report, by(&s.alice)).await?;
    let mut rejected = request.clone();
    rejected.status = ApprovalStatus::Rejected;
    app.listener(
        sync_report_status_from_approval,
        ApprovalRequestResolved { request: rejected },
    )
    .await?;
    assert_eq!(stored(&s.report).await?.status, Status::Rejected);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_rejecting_moderator_through_approvals_settles_the_report(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let s = scene().await?;
    moderate(&s.report).requiring([common::r(&s.alice)]).open().await?;
    let mut input = Reject::new(s.report.model_ref(), common::r(&s.alice));
    input.reason = Some("nope".to_owned());
    approvals().await?.reject(input).await?;
    let report = stored(&s.report).await?;
    assert_eq!(report.status, Status::Rejected);
    assert_eq!(report.resolution_note.as_deref(), Some("nope"));
    assert_eq!(report.resolved_by(), Some(ModelRef::of(&s.alice)));
    Ok(())
}
