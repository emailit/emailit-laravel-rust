use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::http::client::{self, Client};
use laravel::mail::{Address, Email, SentMessage, Transport};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{ConfigError, DeliveryError, EmailitConfig, Meta, ScheduledAt, Template, Tracking};

/// Aggregate attachment size limit matching Laravel's 25 MiB limit.
const ATTACHMENT_LIMIT: usize = 25 * 1024 * 1024;

static CLIENT: LazyLock<Client> = LazyLock::new(Client::for_provider);

#[derive(Deserialize)]
struct SendResponse {
    id: Option<String>,
}

/// Sends rendered Laravel emails through Emailit's `POST /v2/emails` API.
#[derive(Debug)]
pub struct EmailitTransport {
    settings: EmailitConfig,
    endpoint: String,
}

impl EmailitTransport {
    /// Build a transport from `settings`, validating the API key, endpoint URL, and timeout.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the API key is missing/invalid, the endpoint URL is invalid,
    /// or the timeout is zero.
    pub fn new(settings: EmailitConfig) -> Result<Self, ConfigError> {
        let base_url = settings.validated_base_url()?;
        let endpoint = format!("{base_url}/v2/emails");

        Ok(Self { settings, endpoint })
    }

    /// Return the resolved `POST /v2/emails` endpoint URL.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }
}

impl Transport for EmailitTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let body = build_payload(email).await?;

        let mut request = CLIENT
            .post(&self.endpoint)
            .token(&self.settings.api_key)
            .header("Accept", "application/json")
            .header(
                "User-Agent",
                concat!("emailit-laravel-rust/", env!("CARGO_PKG_VERSION")),
            )
            .json(body)
            .timeout(self.settings.timeout);

        if !email.id().is_empty() {
            request = request.header("Idempotency-Key", email.id());
        }

        let response = request
            .send()
            .await
            .map_err(|error| laravel::Error::new(500, error).context("couldn't reach Emailit"))?;

        if !response.successful() {
            let status = response.status().as_u16();
            let raw_body = response.text().into_owned();
            let message = extract_error_message(&raw_body, status);

            return Err(laravel::Error::new(
                500,
                DeliveryError::Api {
                    status,
                    message,
                    body: raw_body,
                    source: client::Error::Status(Box::new(response)),
                },
            ));
        }

        let sent = response
            .json::<SendResponse>()
            .ok()
            .and_then(|created| created.id)
            .filter(|id| !id.is_empty())
            .map_or_else(SentMessage::default, SentMessage::new);

        Ok(sent)
    }
}

async fn build_payload(email: &Email) -> laravel::Result<Value> {
    let mut fields = Map::new();
    fields.insert("from".into(), email.from().to_string().into());
    fields.insert("to".into(), format_addresses(email.to()).into());

    for (key, list) in [
        ("cc", email.cc()),
        ("bcc", email.bcc()),
        ("reply_to", email.reply_to()),
    ] {
        if !list.is_empty() {
            fields.insert(key.into(), format_addresses(list).into());
        }
    }

    if !email.subject().is_empty() {
        fields.insert("subject".into(), email.subject().into());
    }

    if let Some(html) = email.html() {
        fields.insert("html".into(), html.into());
    }

    if let Some(text) = email.text() {
        fields.insert("text".into(), text.into());
    }

    if !email.headers().is_empty() {
        let headers: Map<String, Value> = email
            .headers()
            .iter()
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect();
        fields.insert("headers".into(), Value::Object(headers));
    }

    let mut meta = Map::new();
    for (name, value) in email.tags() {
        meta.insert(name.clone(), Value::String(value.clone()));
    }
    if let Some(extra_meta) = email.option::<Meta>()? {
        for (name, value) in extra_meta.values {
            meta.insert(name, Value::String(value));
        }
    }
    if !meta.is_empty() {
        fields.insert("meta".into(), Value::Object(meta));
    }

    if !email.attachments().is_empty() {
        let mut attachments = Vec::with_capacity(email.attachments().len());
        let mut remaining = ATTACHMENT_LIMIT;

        for attachment in email.attachments() {
            let mut entry = json!({
                "filename": attachment.file_name(),
                "content_type": attachment.mime_type(),
            });
            let entry_fields = entry
                .as_object_mut()
                .expect("attachment entry is a JSON object");

            if let Some(url) = attachment.url() {
                entry_fields.insert("url".into(), Value::String(url.to_owned()));
            } else {
                let bytes = attachment.bytes().await?;
                remaining = remaining
                    .checked_sub(bytes.len())
                    .ok_or_else(|| laravel::Error::new(413, DeliveryError::AttachmentsTooLarge))?;
                entry_fields.insert("content".into(), Value::String(STANDARD.encode(&bytes)));
            }

            if let Some(content_id) = attachment.content_id() {
                entry_fields.insert("content_id".into(), Value::String(content_id.to_owned()));
            }

            attachments.push(entry);
        }

        fields.insert("attachments".into(), Value::Array(attachments));
    }

    if let Some(template) = email.option::<Template>()? {
        if !template.id.is_empty() {
            fields.insert("template".into(), Value::String(template.id));
        }
        if !template.variables.is_empty() {
            fields.insert("variables".into(), Value::Object(template.variables));
        }
    }

    if let Some(scheduled) = email.option::<ScheduledAt>()?
        && !scheduled.at.is_empty()
    {
        fields.insert("scheduled_at".into(), Value::String(scheduled.at));
    }

    if let Some(tracking) = email.option::<Tracking>()?
        && !tracking.is_empty()
    {
        fields.insert("tracking".into(), serde_json::to_value(tracking)?);
    }

    Ok(Value::Object(fields))
}

fn format_addresses(addresses: &[Address]) -> Vec<String> {
    addresses.iter().map(ToString::to_string).collect()
}

fn extract_error_message(body: &str, status: u16) -> String {
    if let Ok(parsed) = serde_json::from_str::<Value>(body) {
        if let Some(error) = parsed.get("error") {
            if let Some(err_str) = error.as_str() {
                if let Some(msg) = parsed.get("message").and_then(Value::as_str) {
                    return format!("{err_str}: {msg}");
                }
                if let Some(details) = parsed.get("details").and_then(Value::as_str) {
                    return format!("{err_str}: {details}");
                }
                if let Some(validation) = parsed.get("validation_errors").and_then(Value::as_array)
                {
                    let items: Vec<&str> = validation.iter().filter_map(Value::as_str).collect();
                    if !items.is_empty() {
                        return format!("{err_str}: {}", items.join("; "));
                    }
                }
                return err_str.to_owned();
            }
            if let Some(msg) = error.get("message").and_then(Value::as_str) {
                return msg.to_owned();
            }
        }
        if let Some(msg) = parsed.get("message").and_then(Value::as_str) {
            return msg.to_owned();
        }
    }

    let trimmed = body.trim();
    if trimmed.is_empty() {
        format!("API request failed with status {status}")
    } else {
        trimmed.to_owned()
    }
}
