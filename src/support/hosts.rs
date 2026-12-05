//! The host models registered with the provider: which reportable rows to lock while a report is
//! filed, and how to tell whether a subject or reporter exists.

use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::RwLock;

use laravel::db::col;
use laravel::model::Model;
use package_toolkit_for_rust_laravel::database;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::ReportsError;
use crate::keys::{self, HostKey};

type Boxed<T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send>>;
/// Reads the row keyed `id`, locking it `FOR UPDATE` when the flag is set: whether it exists.
type ExistsFn = fn(HostKey, bool) -> Boxed<bool>;

/// The registry, one entry per morph name.
#[derive(Default)]
pub struct HostModels {
    entries: RwLock<BTreeMap<&'static str, ExistsFn>>,
}

impl std::fmt::Debug for HostModels {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self
            .entries
            .read()
            .map_or_else(|_| Vec::new(), |entries| entries.keys().copied().collect());
        formatter.debug_struct("HostModels").field("models", &names).finish()
    }
}

impl HostModels {
    /// Registers `M`.
    pub(crate) fn register<M: Model<Key = HostKey>>(&self) {
        if let Ok(mut entries) = self.entries.write() {
            entries.insert(M::META.morph, exists::<M>);
        }
    }

    /// Whether `model` exists, locking its row `FOR UPDATE` when `lock` is set. `None` when its
    /// type isn't registered: the package can't read an unregistered table. A soft-deleted row
    /// still exists, as a trashed Eloquent model does for the PHP twin.
    pub(crate) async fn exists(&self, model: &ModelRef, lock: bool) -> Result<Option<bool>, ReportsError> {
        let id = key(model)?;
        let entry = self
            .entries
            .read()
            .ok()
            .and_then(|entries| entries.get(model.kind.as_str()).copied());
        match entry {
            Some(read) => Ok(Some(read(id, lock).await?)),
            None => Ok(None),
        }
    }
}

fn exists<M: Model<Key = HostKey>>(id: HostKey, lock: bool) -> Boxed<bool> {
    Box::pin(async move {
        let query = database::query::<M>().filter(col(format!("{}.{}", M::META.table, M::META.key.name())).eq(id));
        let query = if lock { query.lock_for_update() } else { query };
        Ok(query.first().await?.is_some())
    })
}

/// The key of `model` as this build stores it ([`HostKey`]), in its canonical spelling only:
/// `"05"` never names row 5.
pub(crate) fn key(model: &ModelRef) -> Result<HostKey, ReportsError> {
    keys::parse(&model.id).ok_or_else(|| ReportsError::UnsupportedKey(model.clone()))
}
