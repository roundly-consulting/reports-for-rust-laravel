//! The service provider: config, the API, the host model registry, the migration, the commands,
//! the approvals listener and `ReportCreated`.

use std::fmt;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::event::Event;
use laravel::foundation::ServiceProvider;
use laravel::model::Created;
use package_toolkit_for_rust_laravel::reference;

use crate::config::ReportsConfig;
use crate::contract::ReportsApi;
use crate::error::ReportsError;
use crate::events::ReportCreated;
use crate::manager::ReportsManager;
use crate::models::Report;
use crate::support::hosts::HostModels;
use crate::traits::{GivesReports, HasReports};

laravel::db::migrations!(fn migrations = "database/migrations");

type Registration = Arc<dyn Fn(&HostModels) + Send + Sync>;

/// Registers the package: config, the [`ReportsApi`], the migration, the `reports:*` commands,
/// the listener that settles moderated reports, and the host models it reads back.
///
/// ```ignore
/// providers.add(ApprovalsServiceProvider::new());
/// providers.add(ReportsServiceProvider::new().reportable::<Post>().reporter::<User>());
/// ```
///
/// Approvals' provider must be registered too: a report's moderation runs on it.
#[derive(Clone, Default)]
pub struct ReportsServiceProvider {
    models: Vec<Registration>,
}

impl fmt::Debug for ReportsServiceProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReportsServiceProvider")
            .field("models", &self.models.len())
            .finish()
    }
}

impl ReportsServiceProvider {
    /// The provider, with no host models yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the reportable model `M`: filings about one of its rows lock that row too
    /// (`SELECT … FOR UPDATE`), and a reference to a missing row is refused. Filings about any
    /// subject serialise on the toolkit's lock on the reference either way.
    #[must_use]
    pub fn reportable<M: HasReports>(mut self) -> Self {
        self.models.push(Arc::new(HostModels::register::<M>));
        self
    }

    /// Registers the reporter model `M`: a reference to a missing row is refused.
    #[must_use]
    pub fn reporter<M: GivesReports>(mut self) -> Self {
        self.models.push(Arc::new(HostModels::register::<M>));
        self
    }
}

impl ServiceProvider for ReportsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        reference::register_default(app);
        app.instance_as(Arc::new(ReportsManager) as Arc<dyn ReportsApi>);
        let models = HostModels::default();
        for registration in &self.models {
            registration(&models);
        }
        app.instance(models);
        // The PHP model's `$dispatchesEvents`: every insert, factories included.
        app.events()
            .listen_at_dispatch(async |event: Event<Created<Report>>| -> laravel::Result<()> {
                ReportCreated {
                    report: event.model.clone(),
                }
                .dispatch()
                .await
            });
        if app.config().section::<ReportsConfig>().run_migrations {
            app.migrations().add(migrations());
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        app.config()
            .section::<ReportsConfig>()
            .validate()
            .map_err(ReportsError::InvalidConfiguration)?;
        // Moderation runs on approvals: refuse the boot rather than fail on the first moderation.
        if app
            .resolve::<dyn approvals_for_rust_laravel::ApprovalsApi>()
            .await
            .is_err()
        {
            return Err(laravel::Error::msg(
                "reports-for-rust-laravel needs approvals: add `ApprovalsServiceProvider` to the application's providers",
            ));
        }
        Ok(())
    }
}
