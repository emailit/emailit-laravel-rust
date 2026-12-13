# Emailit Laravel Rust

[![Tests](https://img.shields.io/github/actions/workflow/status/emailit/emailit-laravel-rust/tests.yml?label=tests&style=for-the-badge&labelColor=111827)](https://github.com/emailit/emailit-laravel-rust/actions)
[![Crates.io](https://img.shields.io/crates/v/emailit-laravel?style=for-the-badge&labelColor=111827)](https://crates.io/crates/emailit-laravel)
[![License](https://img.shields.io/github/license/emailit/emailit-laravel-rust?style=for-the-badge&labelColor=111827)](https://github.com/emailit/emailit-laravel-rust/blob/main/LICENSE)

[Laravel for Rust](https://github.com/laravel/rust) integration for the [Emailit](https://emailit.com) Email API. Provides a native `laravel::mail::Transport`, typed `TransportOption`s for templates, scheduling, tracking, and metadata, a `ServiceProvider`, and injectable access to the official [Emailit Rust SDK](https://github.com/emailit/emailit-rust).

## Requirements

- Rust 1.99+
- `laravel-rust` 0.3+

## Installation

Add `emailit-laravel` to your `Cargo.toml`:

```bash
cargo add emailit-laravel
```

Register `EmailitServiceProvider` in `src/app.rs`:

```rust
use emailit_laravel::EmailitServiceProvider;
use laravel::Application;

pub fn configure() -> laravel::foundation::ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(EmailitServiceProvider);
        })
}
```

## Configuration

Set your Emailit API key and select the `emailit` mailer in `.env`:

```env
MAIL_MAILER=emailit
EMAILIT_API_KEY=your_api_key
```

Optional environment variables:

```env
EMAILIT_API_BASE=https://api.emailit.com
EMAILIT_TIMEOUT=30
```

### Multiple Mailers

You can register additional named Emailit mailers in `src/app.rs` or `src/config/mail.rs`:

```rust
use emailit_laravel::EmailitConfig;

Application::configure()
    .with_providers(|providers| {
        providers.add(emailit_laravel::EmailitServiceProvider);
    })
    .with_config(|config, env| {
        config.mail.add_mailer(
            "marketing",
            EmailitConfig::new(env.require::<String>("EMAILIT_MARKETING_API_KEY")),
        );
    });
```

## Usage

### Using Laravel Mail (recommended)

Once configured, all `laravel::mail` features work out of the box—including views, plain-text generation, recipients, CC/BCC, reply-to, attachments, inline `embed` images, headers, tags, `mail::queue`, `mail::send_background`, and failover mailers:

```rust
use laravel::mail::{self, Attachment, Message};

mail::to(("user@example.com", "Taylor"))
    .cc("team@example.com")
    .send(
        Message::new()
            .subject("Welcome to Our App")
            .html("<h1>Welcome!</h1>")
            .text("Welcome!")
            .header("List-Unsubscribe", "<https://example.com/unsub>")
            .tag("category", "onboarding")
            .attach(Attachment::from_bytes(pdf_bytes, "invoice.pdf")),
    )
    .await?;
```

### Transport Options (Templates, Scheduling, Tracking, Metadata)

Attach Emailit-specific `TransportOption`s with `Message::with(...)`. Options serialize cleanly across `mail::queue`:

```rust
use emailit_laravel::{Meta, ScheduledAt, Template, Tracking};
use laravel::mail::{self, Message};

// Send with an Emailit hosted template
mail::to("user@example.com")
    .send(
        Message::new().with(
            Template::new("welcome_email")
                .variable("name", "John Doe")
                .variable("company", "Acme Inc"),
        ),
    )
    .await?;

// Schedule delivery, configure tracking, and attach metadata
mail::to("user@example.com")
    .queue(
        Message::new()
            .subject("Product Update")
            .html("<p>Check out what's new!</p>")
            .with(ScheduledAt::new("in 2 hours"))
            .with(Tracking::new().loads(true).clicks(true))
            .with(Meta::new().entry("campaign", "q4_launch")),
    )
    .await?;
```

### Using the Emailit Rust SDK Directly

`EmailitServiceProvider` binds the official [`emailit::Emailit`](https://github.com/emailit/emailit-rust) client as a container singleton, giving you full access to emails, templates, domains, API keys, audiences, subscribers, suppressions, contacts, email verifications, events, and webhooks:

```rust
use emailit_laravel::Emailit;
use emailit_laravel::emailit::CreateEmailBaseOptions;
use laravel::container::Inject;
use laravel::prelude::*;

pub async fn send(emailit: Inject<Emailit>) -> laravel::Result<String> {
    let options = CreateEmailBaseOptions::new(
        "hello@yourdomain.com",
        ["user@example.com"],
        "Hello from Emailit",
    )
    .with_html("<h1>Welcome!</h1>")
    .with_scheduled_at("2026-12-15T10:00:00Z");

    let sent = emailit.emails.send(options).await?;

    Ok(sent.id.unwrap_or_default())
}
```

### Webhook Signature Verification

The full `emailit` crate is re-exported under `emailit_laravel::emailit`:

```rust
use emailit_laravel::emailit::verify_webhook_signature;

verify_webhook_signature(raw_body, signature_header, timestamp_header, &webhook_secret)?;
```

## Testing

The transport uses Laravel's HTTP client, so `laravel::http::client::fake()` and `laravel::mail::fake()` both work cleanly in tests:

```rust
use laravel::http::client;
use laravel::mail::{self, Message};
use serde_json::json;

let http = client::fake()
    .prevent_stray_requests()
    .with(
        "https://api.emailit.com/v2/emails",
        client::response().json(json!({ "id": "em_123" })),
    );

let sent = mail::to("user@example.com")
    .send(Message::new().subject("Hello").text("Hi"))
    .await?;

assert_eq!(sent.id(), Some("em_123"));
http.assert_sent_count(1);
```

## License

MIT — see [LICENSE](LICENSE) for details.
