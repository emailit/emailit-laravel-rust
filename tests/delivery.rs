//! End-to-end delivery tests through the real `laravel-rust` framework.

use std::time::Duration;

use emailit_laravel::{
    ConfigError, DeliveryError, EmailitConfig, EmailitServiceProvider, EmailitTransport, Meta,
    ScheduledAt, Template, Tracking,
};
use laravel::Application;
use laravel::http::client;
use laravel::mail::{self, Attachment, Mailable, Message};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

async fn mock_server(status: u16, body: &'static str) -> (String, JoinHandle<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());

    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        let (head, body_start, length) = loop {
            let mut buffer = [0; 4096];
            let count = socket.read(&mut buffer).await.unwrap();
            assert_ne!(count, 0, "client closed the request before headers");
            bytes.extend_from_slice(&buffer[..count]);
            if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                let head = String::from_utf8(bytes[..end].to_vec()).unwrap();
                let length: usize = head
                    .lines()
                    .find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        key.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse().unwrap())
                    })
                    .unwrap_or(0);
                break (head, end + 4, length);
            }
        };

        while bytes.len() < body_start + length {
            let mut buffer = [0; 4096];
            let count = socket.read(&mut buffer).await.unwrap();
            assert_ne!(count, 0, "client closed the request before body");
            bytes.extend_from_slice(&buffer[..count]);
        }

        let payload = serde_json::from_slice(&bytes[body_start..body_start + length]).unwrap();
        socket
            .write_all(
                format!(
                    "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();

        (head, payload)
    });

    (base, task)
}

async fn captured(task: JoinHandle<(String, Value)>) -> (String, Value) {
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
}

fn app_with_config(settings: EmailitConfig) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(EmailitServiceProvider);
        })
        .with_config(move |config, _| {
            config.mail.default = "emailit".into();
            config.mail.from = ("hello@example.test", "Acme App").into();
            config.set(settings);
        })
        .create()
}

fn full_test_message() -> Message {
    Message::new()
        .from(("sender@example.test", "Acme Sender"))
        .cc("cc@example.test")
        .bcc(["bcc1@example.test", "bcc2@example.test"])
        .reply_to([
            ("support@example.test", "Support"),
            ("sales@example.test", ""),
        ])
        .subject("Welcome aboard")
        .html("<h1>Hello</h1><img src=\"cid:logo\">")
        .text("Hello plain text")
        .header("X-Custom-Header", "custom-value")
        .header("List-Unsubscribe", "<https://example.test/unsub>")
        .tag("category", "onboarding")
        .tag("env", "staging")
        .attach(
            Attachment::from_bytes(b"pdf-bytes".to_vec(), "invoice.pdf")
                .content_type("application/pdf"),
        )
        .embed(
            "logo",
            Attachment::from_bytes(b"png-bytes".to_vec(), "logo.png").content_type("image/png"),
        )
        .attach(
            Attachment::from_url("https://cdn.example.test/guide.pdf")
                .name("guide.pdf")
                .content_type("application/pdf"),
        )
        .with(
            Meta::new()
                .entry("env", "production")
                .entry("plan", "enterprise"),
        )
        .with(ScheduledAt::new("2026-12-20T09:00:00Z"))
        .with(Tracking::new().loads(true).clicks(false))
}

#[laravel::test]
async fn sends_full_email_payload_with_attachments_headers_tags_and_options() {
    let (base, request) = mock_server(
        200,
        r#"{"object":"email","id":"em_full_123","status":"pending"}"#,
    )
    .await;

    let app = app_with_config(EmailitConfig::new("em_test_key").api_base(base));

    let sent = app
        .scope(async || {
            mail::to([("alice@example.test", "Alice"), ("bob@example.test", "")])
                .send(full_test_message())
                .await
                .unwrap()
        })
        .await;

    assert_eq!(sent.id(), Some("em_full_123"));

    let (head, payload) = captured(request).await;
    assert!(head.starts_with("POST /v2/emails HTTP/1.1\r\n"), "{head}");
    let lower = head.to_ascii_lowercase();
    assert!(
        lower.contains("authorization: bearer em_test_key\r\n"),
        "{head}"
    );
    assert!(lower.contains("accept: application/json\r\n"), "{head}");
    assert!(
        lower.contains("content-type: application/json\r\n"),
        "{head}"
    );
    assert!(lower.contains("idempotency-key: "), "{head}");
    assert!(
        lower.contains("user-agent: emailit-laravel-rust/"),
        "{head}"
    );

    assert_eq!(
        payload,
        json!({
            "from": "Acme Sender <sender@example.test>",
            "to": ["Alice <alice@example.test>", "bob@example.test"],
            "cc": ["cc@example.test"],
            "bcc": ["bcc1@example.test", "bcc2@example.test"],
            "reply_to": ["Support <support@example.test>", "sales@example.test"],
            "subject": "Welcome aboard",
            "html": "<h1>Hello</h1><img src=\"cid:logo\">",
            "text": "Hello plain text",
            "headers": {
                "X-Custom-Header": "custom-value",
                "List-Unsubscribe": "<https://example.test/unsub>"
            },
            "meta": {
                "category": "onboarding",
                "env": "production",
                "plan": "enterprise"
            },
            "attachments": [
                {
                    "filename": "invoice.pdf",
                    "content": "cGRmLWJ5dGVz",
                    "content_type": "application/pdf"
                },
                {
                    "filename": "logo.png",
                    "content": "cG5nLWJ5dGVz",
                    "content_type": "image/png",
                    "content_id": "logo"
                },
                {
                    "filename": "guide.pdf",
                    "url": "https://cdn.example.test/guide.pdf",
                    "content_type": "application/pdf"
                }
            ],
            "scheduled_at": "2026-12-20T09:00:00Z",
            "tracking": {
                "loads": true,
                "clicks": false
            }
        })
    );
}

#[laravel::test]
async fn sends_minimal_text_only_email_and_omits_unset_optional_fields() {
    let (base, request) = mock_server(200, r#"{"id":"em_min_1"}"#).await;
    let app = app_with_config(EmailitConfig::new("em_key").api_base(base));

    let sent = app
        .scope(async || {
            mail::to("user@example.test")
                .send(Message::new().subject("Plain").text("Just text"))
                .await
                .unwrap()
        })
        .await;

    assert_eq!(sent.id(), Some("em_min_1"));

    let (_, payload) = captured(request).await;
    assert_eq!(
        payload,
        json!({
            "from": "Acme App <hello@example.test>",
            "to": ["user@example.test"],
            "subject": "Plain",
            "text": "Just text"
        })
    );
}

#[laravel::test]
async fn sends_hosted_template_without_inline_body_or_subject() {
    let (base, request) = mock_server(200, r#"{"id":"em_tpl_1"}"#).await;
    let app = app_with_config(EmailitConfig::new("em_key").api_base(base));

    let sent = app
        .scope(async || {
            mail::to("user@example.test")
                .send(
                    Message::new().with(
                        Template::new("welcome_email")
                            .variable("name", "Taylor")
                            .variable("seats", 5),
                    ),
                )
                .await
                .unwrap()
        })
        .await;

    assert_eq!(sent.id(), Some("em_tpl_1"));

    let (_, payload) = captured(request).await;
    assert_eq!(
        payload,
        json!({
            "from": "Acme App <hello@example.test>",
            "to": ["user@example.test"],
            "template": "welcome_email",
            "variables": {
                "name": "Taylor",
                "seats": 5
            }
        })
    );
}

#[laravel::test]
async fn queued_mail_preserves_emailit_transport_options_headers_and_tags() {
    let (base, request) = mock_server(200, r#"{"id":"em_queued_1"}"#).await;
    let app = app_with_config(EmailitConfig::new("em_queue_key").api_base(base));

    app.scope(async || {
        mail::to("queued@example.test")
            .queue(
                Message::new()
                    .subject("Queued")
                    .html("<p>Hello from queue</p>")
                    .header("X-Queue", "sync")
                    .tag("source", "worker")
                    .with(ScheduledAt::new("in 10 minutes"))
                    .with(Tracking::disabled()),
            )
            .await
            .unwrap();
    })
    .await;

    let (_, payload) = captured(request).await;
    assert_eq!(payload["subject"], "Queued");
    assert_eq!(payload["html"], "<p>Hello from queue</p>");
    assert_eq!(payload["headers"], json!({"X-Queue": "sync"}));
    assert_eq!(payload["meta"], json!({"source": "worker"}));
    assert_eq!(payload["scheduled_at"], "in 10 minutes");
    assert_eq!(
        payload["tracking"],
        json!({"loads": false, "clicks": false})
    );
}

#[laravel::test]
async fn supports_multiple_named_emailit_mailers_with_separate_credentials() {
    struct WelcomeMail {
        label: String,
    }

    impl Mailable for WelcomeMail {
        fn build(&self) -> laravel::Result<Message> {
            Ok(Message::new()
                .subject(format!("From {}", self.label))
                .text("Hi"))
        }
    }

    let (base_a, req_a) = mock_server(200, r#"{"id":"em_a"}"#).await;
    let (base_b, req_b) = mock_server(200, r#"{"id":"em_b"}"#).await;

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(EmailitServiceProvider);
        })
        .with_config(move |config, _| {
            config.mail.add_mailer(
                "transactional",
                EmailitConfig::new("key_a").api_base(base_a),
            );
            config
                .mail
                .add_mailer("marketing", EmailitConfig::new("key_b").api_base(base_b));
        })
        .create();

    app.scope(async || {
        let a = mail::mailer("transactional")
            .to("a@example.test")
            .send(WelcomeMail {
                label: "transactional".into(),
            })
            .await
            .unwrap();
        let b = mail::mailer("marketing")
            .to("b@example.test")
            .send(WelcomeMail {
                label: "marketing".into(),
            })
            .await
            .unwrap();
        assert_eq!(a.id(), Some("em_a"));
        assert_eq!(b.id(), Some("em_b"));
    })
    .await;

    let (head_a, body_a) = captured(req_a).await;
    let (head_b, body_b) = captured(req_b).await;
    assert!(head_a.contains("Bearer key_a"));
    assert!(head_b.contains("Bearer key_b"));
    assert_eq!(body_a["subject"], "From transactional");
    assert_eq!(body_b["subject"], "From marketing");
}

#[laravel::test]
async fn works_with_laravel_http_client_fake_and_normalizes_base_url() {
    for (base, expected_url) in [
        (
            "https://api.emailit.com",
            "https://api.emailit.com/v2/emails",
        ),
        (
            "https://api.emailit.com/",
            "https://api.emailit.com/v2/emails",
        ),
        (
            "https://proxy.example.test/emailit/",
            "https://proxy.example.test/emailit/v2/emails",
        ),
    ] {
        let app = app_with_config(EmailitConfig::new("fake_key").api_base(base));

        app.scope(async || {
            let http = client::fake().prevent_stray_requests().with(
                expected_url,
                client::response().json(json!({"id": "em_fake_1"})),
            );

            let sent = mail::to("user@example.test")
                .send(Message::new().subject("Fake HTTP").html("<p>Hi</p>"))
                .await
                .unwrap();

            assert_eq!(sent.id(), Some("em_fake_1"));
            http.assert_sent_count(1).assert_sent(|req| {
                req.url() == expected_url
                    && req
                        .header("authorization")
                        .is_some_and(|v| v == "Bearer fake_key")
            });
        })
        .await;
    }
}

#[laravel::test]
async fn maps_api_errors_and_preserves_queue_retry_classification() {
    let cases = [
        (
            400,
            r#"{"error":"Validation failed","validation_errors":["Invalid from","Invalid to"]}"#,
            "Validation failed: Invalid from; Invalid to",
            true,
        ),
        (
            401,
            r#"{"error":"Unauthorized","message":"Invalid API key"}"#,
            "Unauthorized: Invalid API key",
            true,
        ),
        (
            422,
            r#"{"error":"Unprocessable Entity","details":"Domain not verified"}"#,
            "Unprocessable Entity: Domain not verified",
            true,
        ),
        (
            429,
            r#"{"error":{"message":"Rate limit exceeded"}}"#,
            "Rate limit exceeded",
            false,
        ),
        (500, "Internal Server Error", "Internal Server Error", false),
    ];

    for (status, body, expected_msg, expected_permanent) in cases {
        let (base, req) = mock_server(status, body).await;
        let app = app_with_config(EmailitConfig::new("em_err_key").api_base(base));

        let err = app
            .scope(async || {
                mail::to("user@example.test")
                    .send(Message::new().subject("Err").text("Hi"))
                    .await
                    .unwrap_err()
            })
            .await;

        assert!(err.to_string().contains(expected_msg), "{err}");
        let delivery = err.downcast_ref::<DeliveryError>().unwrap();
        assert!(matches!(delivery, DeliveryError::Api { status: s, .. } if *s == status));

        let http_err = err
            .chain()
            .find_map(|source| source.downcast_ref::<client::Error>())
            .unwrap();
        let resp_status = http_err.response().unwrap().status().as_u16();
        assert_eq!(resp_status, status);
        assert_eq!(
            client::is_permanent_status(resp_status),
            expected_permanent,
            "HTTP {status}"
        );

        captured(req).await;
    }
}

#[laravel::test]
async fn reports_connection_and_timeout_failures() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());

    let app = app_with_config(
        EmailitConfig::new("em_timeout_key")
            .api_base(base)
            .timeout(Duration::from_millis(50)),
    );

    let err = app
        .scope(async || {
            mail::to("user@example.test")
                .send(Message::new().subject("Slow").text("Hi"))
                .await
                .unwrap_err()
        })
        .await;

    let http_err = err
        .chain()
        .find_map(|source| source.downcast_ref::<client::Error>())
        .unwrap();
    assert!(http_err.is_timeout(), "{err}");

    drop(listener);

    let err = app
        .scope(async || {
            mail::to("user@example.test")
                .send(Message::new().subject("Refused").text("Hi"))
                .await
                .unwrap_err()
        })
        .await;

    assert!(err.to_string().contains("couldn't reach Emailit"), "{err}");
}

#[test]
fn validates_config_and_redacts_api_key_in_debug_output() {
    assert_eq!(
        EmailitTransport::new(EmailitConfig::new("")).unwrap_err(),
        ConfigError::MissingApiKey
    );
    assert_eq!(
        EmailitTransport::new(EmailitConfig::new("   ")).unwrap_err(),
        ConfigError::MissingApiKey
    );
    assert_eq!(
        EmailitTransport::new(EmailitConfig::new("bad\r\nkey")).unwrap_err(),
        ConfigError::InvalidApiKey
    );
    assert_eq!(
        EmailitTransport::new(EmailitConfig::new("ok").timeout(Duration::ZERO)).unwrap_err(),
        ConfigError::InvalidTimeout
    );

    for bad_base in [
        "not-a-url",
        "ftp://api.emailit.com",
        "https://user:pass@api.emailit.com",
        "https://api.emailit.com?foo=bar",
        "https://api.emailit.com#frag",
    ] {
        assert_eq!(
            EmailitTransport::new(EmailitConfig::new("ok").api_base(bad_base)).unwrap_err(),
            ConfigError::InvalidEndpoint,
            "{bad_base}"
        );
    }

    let cfg = EmailitConfig::new("em_super_secret_key");
    let cfg_debug = format!("{cfg:?}");
    assert!(!cfg_debug.contains("em_super_secret_key"));
    assert!(cfg_debug.contains("[redacted]"));

    let transport = EmailitTransport::new(cfg).unwrap();
    assert_eq!(transport.endpoint(), "https://api.emailit.com/v2/emails");
    assert!(!format!("{transport:?}").contains("em_super_secret_key"));
}
