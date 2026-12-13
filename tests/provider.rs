//! Service provider, environment configuration, and SDK client container tests.

use std::time::Duration;

use emailit_laravel::{
    ConfigError, Emailit, EmailitConfig, EmailitServiceProvider, service_provider,
};
use laravel::container::{self, Inject};
use laravel::http::client;
use laravel::mail::{self, Message};
use laravel::testing::prelude::*;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[laravel::test]
async fn service_provider_reads_environment_and_wires_emailit_mailer() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("MAIL_MAILER", "emailit"),
            ("EMAILIT_API_KEY", "em_env_secret"),
            ("EMAILIT_API_BASE", "https://custom.emailit.test"),
            ("EMAILIT_TIMEOUT", "45"),
        ])
        .with_providers(|providers| {
            providers.add(service_provider());
        })
        .create();

    let cfg = app.config().section::<EmailitConfig>();
    assert_eq!(cfg.api_key, "em_env_secret");
    assert_eq!(cfg.api_base, "https://custom.emailit.test");
    assert_eq!(cfg.timeout, Duration::from_secs(45));
    assert_eq!(app.config().mail.default, "emailit");

    app.scope(async || {
        let http = client::fake().prevent_stray_requests().with(
            "https://custom.emailit.test/v2/emails",
            client::response().json(json!({"id": "em_env_1"})),
        );

        let sent = mail::to("user@example.test")
            .send(Message::new().subject("From Env").text("Hello"))
            .await
            .unwrap();

        assert_eq!(sent.id(), Some("em_env_1"));
        http.assert_sent_count(1).assert_sent(|req| {
            req.header("authorization")
                .is_some_and(|v| v == "Bearer em_env_secret")
        });
    })
    .await;
}

#[laravel::test]
async fn application_can_boot_without_api_key_when_using_log_mailer() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("MAIL_MAILER", "log")])
        .with_providers(|providers| {
            providers.add(EmailitServiceProvider);
        })
        .create();

    app.boot().await.unwrap();

    // Resolving the Emailit SDK client without an API key yields a typed ConfigError.
    let err = app
        .scope(async || container::resolve::<Emailit>().await)
        .await
        .err()
        .expect("missing API key should fail client resolution");
    assert!(matches!(
        err.downcast_ref::<ConfigError>(),
        Some(ConfigError::MissingApiKey)
    ));
}

#[laravel::test]
async fn registers_emailit_sdk_client_as_injectable_singleton() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());

    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let n = socket.read(&mut buf).await.unwrap();
        let request = String::from_utf8_lossy(&buf[..n]).into_owned();
        let body = r#"{"data":[{"id":"tem_1","name":"Welcome"}],"page":1,"per_page":20,"total":1,"total_pages":1}"#;
        socket
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        request
    });

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("EMAILIT_API_KEY", "em_sdk_key"),
            ("EMAILIT_API_BASE", base.as_str()),
        ])
        .with_providers(|providers| {
            providers.add(EmailitServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/templates-count", async |emailit: Inject<Emailit>| {
                    let list = emailit.templates.list(None).await.unwrap();
                    list.data.len().to_string()
                });
            });
        })
        .create();

    // Verify singleton identity via container.
    let c1 = app.resolve::<Emailit>().await;
    let c2 = app.resolve::<Emailit>().await;
    assert!(std::ptr::eq(&raw const *c1, &raw const *c2));
    assert_eq!(c1.api_key(), "em_sdk_key");
    assert_eq!(c1.base_url(), base);

    // Verify route injection and live HTTP call through the underlying emailit Rust SDK.
    let response = app.get("/templates-count").await;
    response.assert_ok();
    assert_eq!(response.text(), "1");

    let captured_request = server.await.unwrap();
    assert!(
        captured_request.starts_with("GET /v2/templates HTTP/1.1\r\n"),
        "{captured_request}"
    );
    assert!(
        captured_request
            .to_ascii_lowercase()
            .contains("authorization: bearer em_sdk_key\r\n"),
        "{captured_request}"
    );
}
