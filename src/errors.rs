//! Error types shared by the parser and client layers.

use std::fmt;

/// Stable error categories. An [`Error`] may carry more than one category so a
/// failure can match several sentinels (for example an ExHentai rejected
/// session matches both `SessionExpired` and `NotAuthenticated`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Empty or whitespace-only HTML input, or an empty URL/argument.
    EmptyInput,
    /// A client argument is syntactically invalid.
    InvalidArgument,
    /// A URL is malformed or not allowed for the request.
    InvalidUrl,
    /// `Config` cannot be used to build a client.
    InvalidConfig,
    /// HTML tokenizer or structural parse failure.
    Parse,
    /// The response was not the page kind requested.
    UnexpectedPage,
    /// The site did not accept the current session.
    NotAuthenticated,
    /// A previously working session is no longer valid.
    SessionExpired,
    /// The session is valid but lacks permission.
    PermissionDenied,
    /// The site returned its temporary IP-ban marker.
    IpBanned,
    /// The site answered 429/503 or an equivalent rate limit.
    RateLimited,
    /// A bot challenge or other access gate was returned.
    AccessBlocked,
    /// The gallery was removed, missing or invalid.
    GalleryUnavailable,
    /// A non-200 HTTP status was returned.
    HttpStatus,
    /// The response body exceeded `Config::max_response_bytes`.
    ResponseTooLarge,
    /// The redirect chain exceeded the policy limit.
    TooManyRedirects,
    /// A redirect left the configured origin.
    CrossOriginRedirect,
    /// A list/search parser found no result table.
    NoResultsTable,
    /// A My Tags page did not contain the account API credentials.
    MissingCredentials,
    /// A request attempt or retry wait timed out.
    Timeout,
    /// A request was cancelled.
    Cancelled,
    /// A transport/network failure occurred.
    Network,
}

impl ErrorKind {
    /// Returns the stable snake_case name of the kind.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::EmptyInput => "empty_input",
            ErrorKind::InvalidArgument => "invalid_argument",
            ErrorKind::InvalidUrl => "invalid_url",
            ErrorKind::InvalidConfig => "invalid_config",
            ErrorKind::Parse => "parse",
            ErrorKind::UnexpectedPage => "unexpected_page",
            ErrorKind::NotAuthenticated => "not_authenticated",
            ErrorKind::SessionExpired => "session_expired",
            ErrorKind::PermissionDenied => "permission_denied",
            ErrorKind::IpBanned => "ip_banned",
            ErrorKind::RateLimited => "rate_limited",
            ErrorKind::AccessBlocked => "access_blocked",
            ErrorKind::GalleryUnavailable => "gallery_unavailable",
            ErrorKind::HttpStatus => "http_status",
            ErrorKind::ResponseTooLarge => "response_too_large",
            ErrorKind::TooManyRedirects => "too_many_redirects",
            ErrorKind::CrossOriginRedirect => "cross_origin_redirect",
            ErrorKind::NoResultsTable => "no_results_table",
            ErrorKind::MissingCredentials => "missing_credentials",
            ErrorKind::Timeout => "timeout",
            ErrorKind::Cancelled => "cancelled",
            ErrorKind::Network => "network",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The error type returned by every fallible API in this crate.
#[derive(Debug, Clone)]
pub struct Error {
    kinds: Vec<ErrorKind>,
    message: String,
    status_code: Option<u16>,
}

impl Error {
    /// Creates an error with a single category.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kinds: vec![kind],
            message: message.into(),
            status_code: None,
        }
    }

    /// Creates an error matching several categories. The first category is the
    /// primary one returned by [`Error::kind`].
    pub fn with_kinds(kinds: Vec<ErrorKind>, message: impl Into<String>) -> Self {
        debug_assert!(!kinds.is_empty());
        Self {
            kinds,
            message: message.into(),
            status_code: None,
        }
    }

    /// Returns the primary error category.
    pub fn kind(&self) -> ErrorKind {
        self.kinds.first().copied().unwrap_or(ErrorKind::Parse)
    }

    /// Returns every category this error matches.
    pub fn kinds(&self) -> &[ErrorKind] {
        &self.kinds
    }

    /// Reports whether this error matches `kind` (the Rust equivalent of
    /// `errors.Is`).
    pub fn is(&self, kind: ErrorKind) -> bool {
        self.kinds.contains(&kind)
    }

    /// Returns the HTTP status code for HTTP-status failures.
    pub fn status_code(&self) -> Option<u16> {
        self.status_code
    }

    /// Returns the human-readable error message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Adds an HTTP status code to the error.
    pub fn with_status(mut self, code: u16) -> Self {
        self.status_code = Some(code);
        self
    }

    /// Wraps a parser failure with the parser operation name.
    pub(crate) fn parse_wrap(op: &str, err: Error) -> Self {
        let mut kinds = Vec::with_capacity(err.kinds.len() + 1);
        kinds.push(ErrorKind::Parse);
        for k in err.kinds {
            if !kinds.contains(&k) {
                kinds.push(k);
            }
        }
        Self {
            kinds,
            message: format!("ehentai: {} parse: {}", op, err.message),
            status_code: err.status_code,
        }
    }

    /// Creates a parse error for an operation with an extra category.
    pub(crate) fn parse_kind(op: &str, kind: ErrorKind, detail: &str) -> Self {
        let message = match kind {
            ErrorKind::EmptyInput => "ehentai: empty input".to_string(),
            _ => format!("ehentai: {}", detail),
        };
        let mut kinds = vec![ErrorKind::Parse];
        if kind != ErrorKind::Parse {
            kinds.push(kind);
        }
        Self {
            kinds,
            message: format!("ehentai: {} parse: {}", op, message),
            status_code: None,
        }
    }

    /// Creates a structured HTTP status error.
    pub(crate) fn http_status(status: u16, method: &str, url: &str) -> Self {
        let mut kinds = vec![ErrorKind::HttpStatus];
        match status {
            401 => kinds.push(ErrorKind::NotAuthenticated),
            403 => kinds.push(ErrorKind::PermissionDenied),
            429 | 503 => kinds.push(ErrorKind::RateLimited),
            _ => {}
        }
        Self {
            kinds,
            message: format!("ehentai: HTTP {} for {} {}", status, method, url),
            status_code: Some(status),
        }
    }

    pub(crate) fn invalid_config(detail: impl Into<String>) -> Self {
        Self::new(
            ErrorKind::InvalidConfig,
            format!("ehentai: invalid config: {}", detail.into()),
        )
    }

    pub(crate) fn invalid_argument(detail: impl Into<String>) -> Self {
        Self::new(
            ErrorKind::InvalidArgument,
            format!("ehentai: invalid argument: {}", detail.into()),
        )
    }

    pub(crate) fn invalid_url(detail: impl Into<String>) -> Self {
        Self::new(
            ErrorKind::InvalidUrl,
            format!("ehentai: invalid URL: {}", detail.into()),
        )
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// Convenience result alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;
