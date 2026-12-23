//! Streaming parser for an E-Hentai / ExHentai image page.

use std::sync::LazyLock;

use regex::Regex;
use url::Url;

use crate::errors::{Error, ErrorKind};
use crate::htmlscan::{Scanner, TokenType};

static NL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"nl\('(.+?)'\)").expect("valid nl regex"));

/// Extracts the full-size image `src` and the `nl` fallback `onclick` from a
/// page document. Reports `false` when the document has no `#img` `src` or
/// cannot be tokenized.
pub fn parse_page_image(data: &[u8]) -> (String, String, bool) {
    let (img_url, onclick, ok, err) = parse_page_image_document(data);
    if err.is_some() {
        return (String::new(), String::new(), false);
    }
    (img_url, onclick, ok)
}

/// [`parse_page_image`] with explicit error reporting for empty input and
/// tokenizer failures.
pub fn parse_page_image_with_error(data: &[u8]) -> Result<(String, String, bool), Error> {
    let (img_url, onclick, ok, err) = parse_page_image_document(data);
    match err {
        Some(err) => Err(err),
        None => Ok((img_url, onclick, ok)),
    }
}

pub(crate) fn parse_page_image_document(data: &[u8]) -> (String, String, bool, Option<Error>) {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return (
            String::new(),
            String::new(),
            false,
            Some(Error::parse_kind("page image", ErrorKind::EmptyInput, "")),
        );
    }
    let mut s = Scanner::new_filtered(data, &["id", "src", "onclick"]);
    let mut img_seen = false;
    let mut loadfail_seen = false;
    let mut img_url = String::new();
    let mut onclick = String::new();

    while s.next() {
        let tok = s.token().clone();
        if tok.token_type != TokenType::StartTag && tok.token_type != TokenType::SelfClosingTag {
            continue;
        }
        match tok.id().as_str() {
            "img" if !img_seen => {
                img_seen = true;
                img_url = tok.attr("src").unwrap_or_default();
            }
            "loadfail" if !loadfail_seen => {
                loadfail_seen = true;
                onclick = tok.attr("onclick").unwrap_or_default();
            }
            _ => {}
        }
        if img_seen && loadfail_seen {
            break;
        }
    }
    if let Some(scan_err) = s.err() {
        return (
            String::new(),
            String::new(),
            false,
            Some(Error::parse_wrap("page image", scan_err)),
        );
    }
    if img_url.is_empty() {
        return (String::new(), String::new(), false, None);
    }
    (img_url, onclick, true, None)
}

/// Builds the retry URL for a page whose full-size image failed to load by
/// copying the `nl()` token from the fail anchor's `onclick`.
pub fn build_nl_fallback_url(page_url: &str, onclick: &str) -> String {
    if onclick.is_empty() {
        return String::new();
    }
    let Some(caps) = NL_RE.captures(onclick) else {
        return String::new();
    };
    let Some(nl) = caps.get(1) else {
        return String::new();
    };
    let Ok(mut url) = Url::parse(page_url) else {
        return String::new();
    };
    let escaped = url::form_urlencoded::byte_serialize(nl.as_str().as_bytes()).fold(
        String::new(),
        |mut acc, part| {
            acc.push_str(part);
            acc
        },
    );
    let query = match url.query() {
        Some(existing) if !existing.is_empty() => format!("{}&nl={}", existing, escaped),
        _ => format!("nl={}", escaped),
    };
    url.set_query(Some(&query));
    url.to_string()
}
