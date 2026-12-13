use laravel::config::mail::{CustomMailer, MailerConfig};
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::mail::Drivers;

use crate::{DRIVER, Emailit, EmailitConfig, EmailitTransport};

/// Service provider that integrates Emailit into a Laravel for Rust application.
///
/// Registers:
/// - The [`EmailitConfig`] configuration section from `EMAILIT_API_KEY`, `EMAILIT_API_BASE`,
///   and `EMAILIT_TIMEOUT`
/// - The `emailit` mail driver and `emailit` mailer (selected with `MAIL_MAILER=emailit`)
/// - An [`Emailit`] SDK client singleton resolved via `Inject<Emailit>` or
///   `app.resolve::<Emailit>()`
#[derive(Debug, Clone, Copy, Default)]
pub struct EmailitServiceProvider;

/// Convenience constructor for [`EmailitServiceProvider`], for use in `providers.add(...)`.
#[must_use]
pub const fn service_provider() -> EmailitServiceProvider {
    EmailitServiceProvider
}

impl ServiceProvider for EmailitServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.set(EmailitConfig::from_env(env));
        config.mail.add_mailer(DRIVER, MailerConfig::custom(DRIVER));
    }

    fn register(&self, app: &mut Registrar) {
        register(app.mail());

        app.singleton::<Emailit, _, _>(async |app| {
            app.config()
                .section::<EmailitConfig>()
                .client()
                .map_err(|error| laravel::Error::new(500, error))
        });
    }
}

/// Register only the `emailit` mail driver factory on `drivers`.
///
/// When a mailer has its own [`EmailitConfig`] settings (via `config.mail.add_mailer("marketing",
/// EmailitConfig::new(...))`), those settings are used. Otherwise, the driver falls back to the
/// application's [`EmailitConfig`] configuration section.
pub fn register(drivers: &mut Drivers) {
    drivers.extend(DRIVER, async |app, definition| {
        let settings = match definition.config() {
            MailerConfig::Custom(CustomMailer { settings: None, .. }) => {
                app.config().section::<EmailitConfig>()
            }
            _ => definition.settings::<EmailitConfig>()?,
        };

        EmailitTransport::new(settings.clone()).map_err(|error| laravel::Error::new(500, error))
    });
}
