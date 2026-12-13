use laravel::http::client;

/// Invalid Emailit transport or client configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    /// `EMAILIT_API_KEY` is missing or blank.
    #[error("the Emailit mailer has no API key; set `EMAILIT_API_KEY`")]
    MissingApiKey,
    /// The API key cannot be sent in an HTTP `Authorization` header.
    #[error("the Emailit API key contains invalid HTTP header characters")]
    InvalidApiKey,
    /// `EMAILIT_API_BASE` is not a valid absolute HTTP(S) base URL.
    #[error(
        "the Emailit API base URL must be an absolute HTTP(S) URL without credentials, query, or fragment"
    )]
    InvalidEndpoint,
    /// The configured request timeout is zero.
    #[error("the Emailit timeout must be greater than zero")]
    InvalidTimeout,
}

/// An error returned while delivering an email through Emailit.
#[derive(Debug, thiserror::Error)]
pub enum DeliveryError {
    /// Combined attachments exceed Laravel's 25 MiB limit.
    #[error("Emailit attachments exceed 25 MiB in total")]
    AttachmentsTooLarge,
    /// Emailit rejected the email with a non-2xx HTTP status.
    #[error("Emailit rejected the email with HTTP {status}: {message}")]
    Api {
        /// The HTTP response status code returned by Emailit.
        status: u16,
        /// The extracted error message from Emailit's response.
        message: String,
        /// The raw HTTP response body.
        body: String,
        /// The underlying HTTP client status error so Laravel's queue worker can
        /// distinguish permanent 4xx rejections from retryable errors.
        #[source]
        source: client::Error,
    },
}
