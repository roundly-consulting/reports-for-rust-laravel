//! The key type of the reporter, reported and resolver columns (the PHP twin's
//! `reports.key_type`), chosen at build time because a model's field types can't follow runtime
//! config.

use package_toolkit_for_rust_laravel::reference::RefKey;

#[cfg(all(feature = "ulid-keys", feature = "uuid-keys"))]
compile_error!("enable one of the `ulid-keys` and `uuid-keys` features, not both");

/// The key of a reporter, reported subject or resolver as the `*_id` columns store it: an
/// integer, or a ULID / UUID with the `ulid-keys` / `uuid-keys` feature (`REPORTS_KEY_TYPE`).
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
pub type HostKey = i64;
/// The key of a reporter, reported subject or resolver (the `ulid-keys` feature): the toolkit's
/// `LowerUlid`, bound and stored lower case as PHP's `HasUlids` writes it.
#[cfg(feature = "ulid-keys")]
pub type HostKey = package_toolkit_for_rust_laravel::ulid::LowerUlid;
/// The key of a reporter, reported subject or resolver (the `uuid-keys` feature).
#[cfg(feature = "uuid-keys")]
pub type HostKey = laravel::str::Uuid;

/// A report's own key (the `reports` table's `id`, the PHP twin's `reports.primary_key_type`): an
/// integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys` feature. A moderated report is
/// approvals' subject, keyed by approvals' host key, so it follows the build's key type.
pub type ReportId = approvals_for_rust_laravel::HostKey;

/// The host key type this build stores (`bigint`, `ulid` or `uuid`): what `REPORTS_KEY_TYPE`
/// must say.
#[must_use]
pub const fn host_key_type() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ulid"
    } else if cfg!(feature = "uuid-keys") {
        "uuid"
    } else {
        "bigint"
    }
}

/// The key type in an error message: `integer`, `ULID` or `UUID`.
#[must_use]
pub(crate) const fn described() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ULID"
    } else if cfg!(feature = "uuid-keys") {
        "UUID"
    } else {
        "integer"
    }
}

/// `key` as this build's host key, only in a canonical spelling: an integer as `5` or `"5"`
/// (never `"05"`, `"+5"` or `" 5"`), a UUID in lowercase hyphenated form, a ULID in its 26
/// characters all lower case (as PHP's `HasUlids` and this build store it) or all upper case (as
/// approvals reads it), never mixed. Every spelling binds as the stored key.
#[must_use]
pub(crate) fn parse(key: &RefKey) -> Option<HostKey> {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        key.as_int()
    }
    #[cfg(feature = "uuid-keys")]
    {
        let RefKey::String(text) = key else {
            return None;
        };
        let parsed: HostKey = text.parse().ok()?;
        (parsed.to_string() == *text).then_some(parsed)
    }
    #[cfg(feature = "ulid-keys")]
    {
        let RefKey::String(text) = key else {
            return None;
        };
        let parsed: HostKey = text.parse().ok()?;
        (parsed.to_string() == *text || parsed.to_string().to_ascii_uppercase() == *text).then_some(parsed)
    }
}

/// A stored key as the reference key a model carries.
#[must_use]
#[allow(clippy::trivially_copy_pass_by_ref)] // `Copy` only under the default (integer) build
pub(crate) fn to_ref(id: &HostKey) -> RefKey {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        RefKey::Int(*id)
    }
    #[cfg(any(feature = "ulid-keys", feature = "uuid-keys"))]
    {
        RefKey::String(id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    #[test]
    fn integer_keys_are_canonical() {
        assert_eq!(parse(&RefKey::Int(7)), Some(7));
        assert_eq!(parse(&RefKey::String("7".into())), Some(7));
        for spelling in ["05", "+5", " 5", "-5", "abc", "9223372036854775808"] {
            assert_eq!(parse(&RefKey::String(spelling.into())), None, "{spelling}");
        }
        assert_eq!(to_ref(&9), RefKey::Int(9));
        assert_eq!((host_key_type(), described()), ("bigint", "integer"));
    }

    #[cfg(feature = "uuid-keys")]
    #[test]
    fn uuid_keys_are_canonical() {
        let spelled = "0193b6a2-6f1e-7c3a-9d2b-4c5e6f708192";
        let parsed = parse(&RefKey::String(spelled.into()));
        assert_eq!(parsed.map(|id| id.to_string()).as_deref(), Some(spelled));
        assert_eq!(parse(&RefKey::String(spelled.to_uppercase())), None);
        assert_eq!(parse(&RefKey::Int(5)), None);
        assert_eq!((host_key_type(), described()), ("uuid", "UUID"));
        assert_eq!(parsed.map(|id| to_ref(&id)), Some(RefKey::String(spelled.into())));
    }

    #[cfg(feature = "ulid-keys")]
    #[test]
    fn ulid_keys_are_canonical() {
        let spelled = "01HZY3M5Q8V2N4K6R9T0W1X2Y3";
        let parsed = parse(&RefKey::String(spelled.into()));
        // Stored and printed lower case, as PHP's `HasUlids` writes it: the same key.
        assert_eq!(parsed.map(|id| id.to_string()), Some(spelled.to_lowercase()));
        assert_eq!(parse(&RefKey::String(spelled.to_lowercase())), parsed);
        assert_eq!(parse(&RefKey::String("01HZY3M5Q8V2N4K6R9T0W1x2y3".into())), None);
        assert_eq!(parse(&RefKey::Int(5)), None);
        assert_eq!((host_key_type(), described()), ("ulid", "ULID"));
        assert_eq!(
            parsed.map(|id| to_ref(&id)),
            Some(RefKey::String(spelled.to_lowercase()))
        );
    }
}
