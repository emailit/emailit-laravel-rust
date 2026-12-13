use std::fmt;
use std::time::Duration;

use laravel::config::Env;
use laravel::config::mail::MailerConfig;
use laravel::http::client;
use url::Url;

use crate::{ConfigError, DEFAULT_API_BASE, DEFAULT_TIMEOUT, DRIVER};

/// Configuration for the Emailit mail transport and [`emailit::Emailit`] client.
///
/// Registered automatically as a configuration section by [`crate::EmailitServiceProvider`],
/// and convertible into a [`MailerConfig`] for configuring additional named mailers.
#[derive(Clone, PartialEq, Eq)]
pub struct EmailitConfig {
    /// Emailit API key (`EMAILIT_API_KEY`).
    pub api_key: String,
    /// Emailit API base URL (`EMAILIT_API_BASE`, defaults to `https://api.emailit.com`).
    pub api_base: String,
    /// Request timeout for sending emails (`EMAILIT_TIMEOUT` in seconds, defaults to 30s).
    pub timeout: Duration,
}

impl EmailitConfig {
    /// Create a configuration with the given API key and default base URL and timeout.
    #[must_use]
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            api_base: DEFAULT_API_BASE.to_owned(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Read `EMAILIT_API_KEY`, `EMAILIT_API_BASE`, and `EMAILIT_TIMEOUT` (seconds)
    /// from the Laravel environment.
    #[must_use]
    pub fn from_env(env: &Env) -> Self {
        let api_key = env.get("EMAILIT_API_KEY").unwrap_or_default();
        let api_base = env
            .get::<String>("EMAILIT_API_BASE")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_API_BASE.to_owned());
        let timeout_secs = env
            .get::<u64>("EMAILIT_TIMEOUT")
            .unwrap_or_else(|| DEFAULT_TIMEOUT.as_secs());

        Self {
            api_key,
            api_base,
            timeout: Duration::from_secs(timeout_secs),
        }
    }

    /// Override the Emailit API base URL (for example, a mock server in tests).
    #[must_use]
    pub fn api_base(mut self, api_base: impl Into<String>) -> Self {
        self.api_base = api_base.into();
        self
    }

    /// Override the HTTP request timeout.
    #[must_use]
    pub const fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Build an [`emailit::Emailit`] SDK client from this configuration.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the API key or base URL is invalid.
    pub fn client(&self) -> Result<emailit::Emailit, ConfigError> {
        let base_url = self.validated_base_url()?;
        Ok(emailit::Emailit::with_base_url(&self.api_key, base_url))
    }

    /// Validate credentials, base URL, and timeout, returning the normalized base URL
    /// without trailing slashes.
    pub(crate) fn validated_base_url(&self) -> Result<String, ConfigError> {
        if self.api_key.trim().is_empty() {
            return Err(ConfigError::MissingApiKey);
        }

        client::reqwest::header::HeaderValue::from_str(&format!("Bearer {}", self.api_key))
            .map_err(|_| ConfigError::InvalidApiKey)?;

        if self.timeout.is_zero() {
            return Err(ConfigError::InvalidTimeout);
        }

        let url = Url::parse(self.api_base.trim()).map_err(|_| ConfigError::InvalidEndpoint)?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(ConfigError::InvalidEndpoint);
        }

        Ok(url.as_str().trim_end_matches('/').to_owned())
    }
}

impl Default for EmailitConfig {
    fn default() -> Self {
        Self::new("")
    }
}

impl fmt::Debug for EmailitConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EmailitConfig")
            .field("api_key", &"[redacted]")
            .field("api_base", &self.api_base)
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl From<EmailitConfig> for MailerConfig {
    fn from(settings: EmailitConfig) -> Self {
        MailerConfig::custom(DRIVER).settings(settings).into()
    }
}
