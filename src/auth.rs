//! Authentication state detection and typed auth errors.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::errors::{Error, ErrorKind};
use crate::htmlscan::{Scanner, TokenType};
use crate::types::Site;

/// Describes the authentication outcome of [`crate::Client::check_auth`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthState {
    /// The response was a real authenticated page.
    Authenticated,
    /// No valid login session was presented.
    NotLoggedIn,
    /// The session was rejected (for example an ExHentai sad-panda response).
    SessionExpired,
    /// The site answered 403 or equivalent.
    PermissionDenied,
    /// The temporary IP-ban marker was returned.
    IpBanned,
    /// The site answered 429/503.
    RateLimited,
    /// A challenge or access gate was returned.
    AccessBlocked,
    /// The page was not recognisable as authenticated or as a known rejection
    /// page.
    Unknown,
}

impl AuthState {
    /// Returns the stable snake_case name of the state.
    pub fn as_str(self) -> &'static str {
        match self {
            AuthState::Authenticated => "authenticated",
            AuthState::NotLoggedIn => "not_logged_in",
            AuthState::SessionExpired => "session_expired",
            AuthState::PermissionDenied => "permission_denied",
            AuthState::IpBanned => "ip_banned",
            AuthState::RateLimited => "rate_limited",
            AuthState::AccessBlocked => "access_blocked",
            AuthState::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for AuthState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The result of [`crate::Client::check_auth`]. It is derived from the actual
/// `/mytags` response, never from the mere presence of cookies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthStatus {
    pub authenticated: bool,
    pub state: AuthState,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    pub site: Site,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub final_url: String,
}

static PASSWORD_INPUT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<input\b[^>]*\btype\s*=\s*["']?password\b"#).expect("valid password regex")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageIssue {
    None,
    Empty,
    EmptySkeleton,
    SadPanda,
    IpBanned,
    Login,
    Challenge,
    GalleryUnavailable,
}

pub(crate) fn detect_page_issue(data: &[u8]) -> PageIssue {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return PageIssue::Empty;
    }
    if contains_fold(data, "this ip address has been temporarily banned")
        || contains_fold(data, "ip address has been temporarily banned")
    {
        return PageIssue::IpBanned;
    }
    let lossy = String::from_utf8_lossy(data);
    if PASSWORD_INPUT_RE.is_match(&lossy)
        || contains_fold(data, "you are not logged in")
        || contains_fold(data, "you must be logged in")
    {
        return PageIssue::Login;
    }
    if contains_fold(data, "just a moment...") {
        return PageIssue::Challenge;
    }
    if contains_fold(data, "gallery not available")
        || contains_fold(data, "this gallery has been removed")
        || contains_fold(data, "this gallery does not exist")
        || contains_fold(data, "invalid gallery")
    {
        return PageIssue::GalleryUnavailable;
    }
    if contains_fold(data, "sad panda") {
        return PageIssue::SadPanda;
    }
    if is_sad_panda_skeleton(data) {
        return PageIssue::EmptySkeleton;
    }
    PageIssue::None
}

fn state_for_issue(issue: PageIssue) -> AuthState {
    match issue {
        PageIssue::Empty | PageIssue::EmptySkeleton | PageIssue::SadPanda => {
            AuthState::SessionExpired
        }
        PageIssue::IpBanned => AuthState::IpBanned,
        PageIssue::Login => AuthState::NotLoggedIn,
        PageIssue::Challenge => AuthState::AccessBlocked,
        PageIssue::GalleryUnavailable => AuthState::Unknown,
        PageIssue::None => AuthState::Unknown,
    }
}

fn reason_for_issue(issue: PageIssue) -> &'static str {
    match issue {
        PageIssue::Empty => "empty response body (sad panda or rejected session)",
        PageIssue::EmptySkeleton => "page has no visible body text (sad panda or rejected session)",
        PageIssue::SadPanda => "ExHentai sad panda rejection page",
        PageIssue::IpBanned => "temporary IP ban",
        PageIssue::Login => "login page returned instead of the target page",
        PageIssue::Challenge => "bot challenge page returned",
        PageIssue::GalleryUnavailable => "gallery unavailable",
        PageIssue::None => "",
    }
}

pub(crate) fn auth_error(state: AuthState, reason: &str, kinds: Vec<ErrorKind>) -> Error {
    Error::with_kinds(
        kinds,
        format!("ehentai: authentication failure ({}): {}", state, reason),
    )
}

pub(crate) fn error_for_issue(issue: PageIssue, site: Site) -> Option<Error> {
    match issue {
        PageIssue::Empty | PageIssue::EmptySkeleton | PageIssue::SadPanda => {
            let reason = reason_for_issue(issue);
            if site == Site::ExHentai {
                Some(auth_error(
                    AuthState::SessionExpired,
                    reason,
                    vec![ErrorKind::SessionExpired, ErrorKind::NotAuthenticated],
                ))
            } else {
                Some(auth_error(
                    AuthState::NotLoggedIn,
                    reason,
                    vec![ErrorKind::NotAuthenticated],
                ))
            }
        }
        PageIssue::IpBanned => Some(auth_error(
            AuthState::IpBanned,
            reason_for_issue(issue),
            vec![ErrorKind::IpBanned],
        )),
        PageIssue::Login => Some(auth_error(
            AuthState::NotLoggedIn,
            reason_for_issue(issue),
            vec![ErrorKind::NotAuthenticated],
        )),
        PageIssue::Challenge => Some(auth_error(
            AuthState::AccessBlocked,
            reason_for_issue(issue),
            vec![ErrorKind::AccessBlocked],
        )),
        PageIssue::GalleryUnavailable => Some(Error::new(
            ErrorKind::GalleryUnavailable,
            format!("ehentai: gallery unavailable: {}", reason_for_issue(issue)),
        )),
        PageIssue::None => None,
    }
}

pub(crate) fn check_page_content_impl(data: &[u8], site: Site) -> Result<(), Error> {
    match error_for_issue(detect_page_issue(data), site) {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

pub(crate) fn missing_page_error(data: &[u8], what: &str, site: Site) -> Error {
    if !has_page_content(data) {
        let reason = format!("empty {} response", what);
        if site == Site::ExHentai {
            return auth_error(
                AuthState::SessionExpired,
                &reason,
                vec![ErrorKind::SessionExpired, ErrorKind::NotAuthenticated],
            );
        }
        return auth_error(
            AuthState::NotLoggedIn,
            &reason,
            vec![ErrorKind::NotAuthenticated],
        );
    }
    Error::new(
        ErrorKind::UnexpectedPage,
        format!("ehentai: unexpected page: response is not a {} page", what),
    )
}

pub(crate) fn is_sad_panda_skeleton(data: &[u8]) -> bool {
    let mut s = Scanner::new_filtered(data, &[]);
    while s.next() {
        let tok = s.token();
        match tok.token_type {
            TokenType::Text => {
                if s.in_tag("script") || s.in_tag("style") || s.in_tag("head") {
                    continue;
                }
                if !tok.text.trim().is_empty() {
                    return false;
                }
            }
            TokenType::StartTag | TokenType::SelfClosingTag => match tok.tag.as_str() {
                "html" | "head" | "body" | "title" | "meta" | "link" | "base" | "script"
                | "style" => {}
                _ => return false,
            },
            TokenType::EndTag => {}
        }
    }
    true
}

pub(crate) fn has_page_content(data: &[u8]) -> bool {
    if has_visible_body_text(data) {
        return true;
    }
    let mut s = Scanner::new_filtered(data, &[]);
    while s.next() {
        let tok = s.token();
        if tok.token_type == TokenType::StartTag || tok.token_type == TokenType::SelfClosingTag {
            match tok.tag.as_str() {
                "html" | "head" | "body" | "title" | "meta" | "link" | "base" | "script"
                | "style" => {}
                _ => return true,
            }
        }
    }
    false
}

fn has_visible_body_text(data: &[u8]) -> bool {
    let mut s = Scanner::new_filtered(data, &[]);
    while s.next() {
        let tok = s.token();
        if tok.token_type != TokenType::Text {
            continue;
        }
        if s.in_tag("script") || s.in_tag("style") || s.in_tag("head") {
            continue;
        }
        if !tok.text.trim().is_empty() {
            return true;
        }
    }
    false
}

pub(crate) fn contains_fold(data: &[u8], needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let needle = needle.as_bytes();
    let n = needle.len();
    if n > data.len() {
        return false;
    }
    let first = lower_ascii(needle[0]);
    for window in data.windows(n) {
        if lower_ascii(window[0]) != first {
            continue;
        }
        if window
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| lower_ascii(*a) == lower_ascii(*b))
        {
            return true;
        }
    }
    false
}

fn lower_ascii(b: u8) -> u8 {
    if b.is_ascii_uppercase() {
        b + (b'a' - b'A')
    } else {
        b
    }
}

pub(crate) fn has_my_tags_markers(data: &[u8]) -> bool {
    contains_attr_value(data, "usertag_form") || contains_attr_value(data, "tagset_form")
}

fn contains_attr_value(data: &[u8], value: &str) -> bool {
    for quote in ['"', '\'', '\0'] {
        let pattern = if quote == '\0' {
            format!("id={}", value)
        } else {
            format!("id={}{}{}", quote, value, quote)
        };
        if contains_fold(data, &pattern) {
            return true;
        }
    }
    false
}

/// Used by the client's `check_auth` implementation to map an issue to an auth
/// status.
pub(crate) fn status_for_issue(issue: PageIssue) -> (AuthState, &'static str) {
    (state_for_issue(issue), reason_for_issue(issue))
}
