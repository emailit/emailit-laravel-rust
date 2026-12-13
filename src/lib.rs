//! Laravel for Rust integration for the [Emailit](https://emailit.com) Email API.
//!
//! Provides a native [`laravel::mail::Transport`] for sending email through
//! Emailit's `/v2/emails` API, typed [`laravel::mail::TransportOption`] helpers
//! for templates, scheduling, tracking, and metadata, a [`laravel::foundation::ServiceProvider`]
//! that wires `MAIL_MAILER=emailit` and registers the official [`emailit::Emailit`]
//! SDK client in the Laravel container for direct API access.

mod config;
mod error;
mod options;
mod provider;
mod transport;

use std::time::Duration;

/// The default mail driver and mailer name registered by [`EmailitServiceProvider`].
pub const DRIVER: &str = "emailit";

/// The default Emailit API base URL.
pub const DEFAULT_API_BASE: &str = "https://api.emailit.com";

/// The default HTTP request timeout for sending emails via Emailit.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

pub use config::EmailitConfig;
pub use emailit;
pub use emailit::Emailit;
pub use error::{ConfigError, DeliveryError};
pub use options::{Meta, ScheduledAt, Template, Tracking};
pub use provider::{EmailitServiceProvider, register, service_provider};
pub use transport::EmailitTransport;
