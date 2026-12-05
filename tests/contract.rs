//! The PHP twin's contract fixtures: the reports table and a fixed scenario's vocabulary, stored
//! rows, event sequence and error messages.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::{LazyLock, Mutex};

use approvals_for_rust_laravel::{ApprovalRequest, ApprovalRule};
use enums_for_rust_laravel::Helpers;
use laravel::event::Event;
use laravel::model::Model;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use reports_for_rust_laravel::events::{
    ReportCreated, ReportRejected, ReportResolved, ReportStatusChanged, ReportThresholdReached,
};
use reports_for_rust_laravel::{
    Decision, GivesReports, Prune, Reason, Report, ReportsError, Status, moderate, report, reports,
};
use serde_json::{Value, json};

use common::{Post, User};

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the PostgreSQL leg checks behaviour only.
    if laravel::db::default_connection()?.driver() != laravel::db::Driver::Sqlite {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(common::DIR, "contract/schema.sqlite.json", &["reports"])
        .await
}

fn int(key: &RefKey) -> Option<i64> {
    match key {
        RefKey::Int(id) => Some(*id),
        RefKey::String(_) => None,
    }
}

/// The events the scenario dispatched, in order, with their raw ids.
static EVENTS: LazyLock<Mutex<Vec<Value>>> = LazyLock::new(Mutex::default);

fn record(event: Value) {
    if let Ok(mut events) = EVENTS.lock() {
        events.push(event);
    }
}

fn subject(reference: &ModelRef) -> Value {
    match reference.id {
        RefKey::Int(id) => json!({ "type": reference.kind, "id": id }),
        RefKey::String(ref id) => json!({ "type": reference.kind, "id": id }),
    }
}

fn create_scenario() -> Application {
    common::configure_with(common::provider(), &[("REPORTS_THRESHOLD", "2")])
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: Event<ReportCreated>| {
                record(json!({ "event": "ReportCreated", "report": event.report.id }));
            });
            events.listen_at_dispatch(async |event: Event<ReportStatusChanged>| {
                record(json!({
                    "event": "ReportStatusChanged",
                    "report": event.report.id,
                    "status_before": event.status_before.as_str(),
                    "status_now": event.status_now.as_str(),
                }));
            });
            events.listen_at_dispatch(async |event: Event<ReportResolved>| {
                record(json!({ "event": "ReportResolved", "report": event.report.id }));
            });
            events.listen_at_dispatch(async |event: Event<ReportRejected>| {
                record(json!({ "event": "ReportRejected", "report": event.report.id }));
            });
            events.listen_at_dispatch(async |event: Event<ReportThresholdReached>| {
                record(json!({
                    "event": "ReportThresholdReached",
                    "subject": subject(&event.subject),
                    "count": event.count,
                    "threshold": event.threshold,
                }));
            });
        })
        .create()
}

/// The message of the error a call failed with.
fn message<T: std::fmt::Debug>(result: Result<T, ReportsError>) -> String {
    match result {
        Ok(value) => panic!("expected the call to fail, got {value:?}"),
        Err(error) => error.to_string(),
    }
}

/// Ids relative to the scenario's first report, user and post (the PostgreSQL leg keeps counting
/// across tests, and the tables count independently).
struct Base {
    report: i64,
    user: i64,
    post: i64,
}

impl Base {
    fn reference(&self, kind: Option<&String>, id: Option<i64>) -> Value {
        match (kind, id) {
            (Some(kind), Some(id)) => {
                let base = if kind == Post::META.morph { self.post } else { self.user };
                json!({ "type": kind, "id": id - base + 1 })
            }
            _ => Value::Null,
        }
    }

    fn event(&self, mut event: Value) -> Value {
        if let Some(report) = event.get_mut("report")
            && let Some(id) = report.as_i64()
        {
            *report = json!(id - self.report + 1);
        }
        if let Some(subject) = event.get_mut("subject")
            && let Some(id) = subject["id"].as_i64()
        {
            subject["id"] = json!(id - self.post + 1);
        }
        event
    }
}

#[allow(clippy::too_many_lines)]
#[laravel::test(app = create_scenario)]
async fn the_wire_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    if let Ok(mut events) = EVENTS.lock() {
        events.clear();
    }
    let ada = common::user("ada").await?;
    let bob = common::user("bob").await?;
    let cyd = common::user("cyd").await?;
    let dan = common::user("dan").await?;
    let first = common::post("first").await?;
    let second = common::post("second").await?;
    let (ada_ref, bob_ref, cyd_ref, dan_ref) = (common::r(&ada), common::r(&bob), common::r(&cyd), common::r(&dan));
    let (first_ref, second_ref) = (common::r(&first), common::r(&second));
    let api = reports().await?;

    let r1 = report(first_ref.clone())
        .by(ada_ref.clone())
        .reason(Reason::Spam)
        .because("Spam links.")
        .create()
        .await?;
    let base = Base {
        report: r1.id,
        user: ada.id,
        post: first.id,
    };
    let duplicate = message(report(first_ref.clone()).by(ada_ref.clone()).create().await);
    let r2 = report(first_ref.clone())
        .as_guest("guest-hash")
        .reason("abuse")
        .create()
        .await?;
    let r3 = bob
        .give_report_to(&second_ref, Some("Off topic.".to_owned()), None)
        .await?;

    let r1 = api.review(&r1).await?;
    let r1 = api
        .resolve(&r1, Decision::new().by(cyd_ref.clone()).note("Removed."))
        .await?;
    let r2 = api.reject(&r2, Decision::new().note("No violation.")).await?;
    api.change_status(&r2, Status::Pending).await?;
    api.close(&r1).await?;
    let invalid_transition = message(api.close(&r3).await);

    let r4 = report(second_ref.clone())
        .by(dan_ref.clone())
        .reason(Reason::Harassment)
        .create()
        .await?;
    let request = moderate(&r4)
        .requiring([ada_ref.clone(), bob_ref.clone(), cyd_ref.clone()])
        .rule(ApprovalRule::Quorum)
        .quorum(2)
        .open()
        .await?;
    let already_open = message(moderate(&r4).requiring([ada_ref.clone()]).open().await);
    let without_actor = message(api.resolve(&r4, Decision::new()).await);
    let raw_move = message(api.change_status(&r4, Status::Rejected).await);
    let not_a_moderator = message(api.reject(&r4, Decision::new().by(dan_ref.clone())).await);
    api.resolve(&r4, Decision::new().by(ada_ref.clone()).note("Agreed."))
        .await?;
    api.resolve(&r4, Decision::new().by(bob_ref.clone()).note("Spam."))
        .await?;
    let settled = message(moderate(&r4).requiring([ada_ref.clone()]).open().await);

    report(second_ref.clone())
        .by(cyd_ref.clone())
        .reason(Reason::Inappropriate)
        .create()
        .await?;
    let missing_moderators = message(moderate(&r3).open().await);
    let unknown_reason = message(
        report(second_ref.clone())
            .by(ada_ref.clone())
            .reason("angry")
            .create()
            .await,
    );
    let unsaved_subject = message(
        report(ModelRef::new(Post::META.morph, second.id + 1_000))
            .by(ada_ref.clone())
            .create()
            .await,
    );
    let unsaved_reporter = message(
        report(second_ref.clone())
            .by(ModelRef::new(User::META.morph, dan.id + 1_000))
            .create()
            .await,
    );

    let recount: Vec<Value> = api
        .open_counts(1)
        .await?
        .iter()
        .map(|row| {
            json!({
                "subject": base.reference(Some(&row.subject.kind), int(&row.subject.id)),
                "open_reports": row.open_reports,
            })
        })
        .collect();

    let missing_window = message(api.prune(Prune::configured()).await);
    app.travel(31.days());
    let pruned = api.prune(Prune::older_than(30)).await?;
    app.travel_back();

    let relative = |message: String| -> String {
        let mut message = message;
        for (raw, relative) in [
            (r1.id, r1.id - base.report + 1),
            (r2.id, r2.id - base.report + 1),
            (r3.id, r3.id - base.report + 1),
            (r4.id, r4.id - base.report + 1),
        ] {
            message = message.replace(&format!("[{raw}]"), &format!("[{relative}]"));
        }
        for user in [&ada, &bob, &cyd, &dan] {
            message = message.replace(
                &format!("UserTestModel#{}]", user.id),
                &format!("UserTestModel#{}]", user.id - base.user + 1),
            );
        }
        message
    };

    let rows: Vec<Value> = Report::query()
        .order_by(Report::id.asc())
        .get()
        .await?
        .iter()
        .map(|row| {
            json!({
                "id": row.id - base.report + 1,
                "reporter": base.reference(row.reporter_type.as_ref(), row.reporter_id),
                "reported": base.reference(row.reported_type.as_ref(), row.reported_id),
                "resolved_by": base.reference(row.resolved_by_type.as_ref(), row.resolved_by_id),
                "status": row.status.as_str(),
                "reason": row.reason,
                "description": row.description,
                "resolution_note": row.resolution_note,
                "guest_identifier": row.guest_identifier,
                "resolved": row.resolved_at.is_some(),
                "trashed": row.deleted_at.is_some(),
            })
        })
        .collect();

    let mut statuses = serde_json::Map::new();
    for status in Status::ALL {
        statuses.insert(
            status.as_str().to_owned(),
            json!({
                "label": status.label(),
                "terminal": status.is_terminal(),
                "transitions": status.allowed_transitions().iter().map(|to| to.as_str()).collect::<Vec<_>>(),
            }),
        );
    }

    let request = ApprovalRequest::query()
        .find(request.id)
        .await?
        .ok_or_else(|| laravel::Error::msg("the moderation request is gone"))?;
    let events: Vec<Value> = EVENTS
        .lock()
        .map_or_default(|events| events.iter().cloned().map(|event| base.event(event)).collect());

    let fixture = json!({
        "statuses": statuses,
        "open_statuses": Status::OPEN.iter().map(|status| status.as_str()).collect::<Vec<_>>(),
        "reasons": api.reasons()?,
        "default_reason": api.default_reason()?,
        "custom_reason_label": api.reason_label("custom-slug"),
        "moderation": {
            "subject": {
                "type": request.subject_type,
                "id": request.subject_id.map(|id| id - base.report + 1),
            },
            "rule": request.rule.as_str(),
            "quorum": request.quorum,
            "required_approvers": request.required_approvers,
            "status": request.status,
        },
        "rows": rows,
        "events": events,
        "recount": recount,
        "pruned": pruned,
        "errors": {
            "duplicate": relative(duplicate),
            "invalid_transition": relative(invalid_transition),
            "moderation_already_open": relative(already_open),
            "moderator_required_without_actor": relative(without_actor),
            "moderator_required_raw_move": relative(raw_move),
            "not_a_moderator": relative(not_a_moderator),
            "moderation_settled": relative(settled),
            "missing_moderators": relative(missing_moderators),
            "unknown_reason": unknown_reason,
            "unsaved_subject": unsaved_subject,
            "unsaved_reporter": unsaved_reporter,
            "missing_prune_window": missing_window,
        },
    });

    testing_for_rust_laravel::goldens::assert_json_matches(common::DIR, "contract/wire.json", &fixture);
    Ok(())
}
