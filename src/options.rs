use std::collections::BTreeMap;

use laravel::mail::TransportOption;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Render an email using an Emailit hosted template instead of (or as a fallback for)
/// inline HTML/text content.
///
/// Attach to a [`laravel::mail::Message`] with `.with(...)`:
///
/// ```
/// use emailit_laravel::Template;
/// use laravel::mail::Message;
///
/// let message = Message::new()
///     .with(
///         Template::new("welcome_email")
///             .variable("name", "Taylor")
///             .variable("company", "Laravel"),
///     );
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Template {
    /// Template alias or ID (e.g. `"welcome_email"` or `"tem_..."`).
    pub id: String,
    /// Template merge variables.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub variables: Map<String, Value>,
}

impl Template {
    /// Use the published Emailit template identified by `id` (alias or template ID).
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            variables: Map::new(),
        }
    }

    /// Set a merge variable on the template.
    #[must_use]
    pub fn variable(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.variables.insert(key.into(), value.into());
        self
    }
}

impl TransportOption for Template {
    const NAME: &'static str = "emailit.template";
}

/// Schedule an email for future delivery through Emailit.
///
/// Accepts an ISO-8601 timestamp (e.g. `"2026-12-15T10:00:00Z"`), a Unix timestamp
/// string, or a natural-language expression supported by Emailit (e.g. `"in 2 hours"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledAt {
    /// The scheduled send time passed to Emailit's `scheduled_at` field.
    pub at: String,
}

impl ScheduledAt {
    /// Schedule the email for the given send time.
    #[must_use]
    pub fn new(at: impl Into<String>) -> Self {
        Self { at: at.into() }
    }
}

impl TransportOption for ScheduledAt {
    const NAME: &'static str = "emailit.scheduled_at";
}

/// Override open and click tracking for a single email sent through Emailit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tracking {
    /// Override open/load tracking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loads: Option<bool>,
    /// Override link click tracking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clicks: Option<bool>,
}

impl Tracking {
    /// Create a tracking override with neither field set yet.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            loads: None,
            clicks: None,
        }
    }

    /// Enable both open and click tracking.
    #[must_use]
    pub const fn enabled() -> Self {
        Self {
            loads: Some(true),
            clicks: Some(true),
        }
    }

    /// Disable both open and click tracking.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            loads: Some(false),
            clicks: Some(false),
        }
    }

    /// Enable or disable open/load tracking.
    #[must_use]
    pub const fn loads(mut self, loads: bool) -> Self {
        self.loads = Some(loads);
        self
    }

    /// Enable or disable link click tracking.
    #[must_use]
    pub const fn clicks(mut self, clicks: bool) -> Self {
        self.clicks = Some(clicks);
        self
    }

    pub(crate) const fn is_empty(self) -> bool {
        self.loads.is_none() && self.clicks.is_none()
    }
}

impl TransportOption for Tracking {
    const NAME: &'static str = "emailit.tracking";
}

/// Attach arbitrary key-value string metadata (`meta`) to an email sent through Emailit.
///
/// Any tags added with [`laravel::mail::Message::tag`] are also forwarded into `meta`;
/// entries set with [`Meta`] take precedence when keys collide.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    /// Key-value metadata pairs sent in the `meta` field.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
}

impl Meta {
    /// Create an empty metadata collection.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }

    /// Insert a metadata key-value entry.
    #[must_use]
    pub fn entry(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(key.into(), value.into());
        self
    }
}

impl TransportOption for Meta {
    const NAME: &'static str = "emailit.meta";
}
