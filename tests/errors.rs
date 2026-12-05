//! The status each error responds with: approvals' refusals keep approvals' own.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

use approvals_for_rust_laravel::{ApprovalStatus, ApprovalsError};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::ReportsError;

fn status(error: ReportsError) -> u16 {
    laravel::Error::from(error).status().as_u16()
}

#[test]
fn an_approvals_refusal_responds_with_approvals_own_status() {
    assert_eq!(
        status(ApprovalsError::NotAuthorized(ModelRef::new("user", 7_i64)).into()),
        403
    );
    let closed = ApprovalsError::ClosedRequest {
        request: 1,
        status: ApprovalStatus::Approved,
    };
    assert_eq!(status(closed.into()), 409);
    assert_eq!(status(ApprovalsError::InvalidConfirmationPayload.into()), 422);
    assert_eq!(status(ReportsError::MissingReport(1)), 404);
}
