//! Streaming parser for a gallery page-list document.

use std::sync::LazyLock;

use regex::Regex;
use url::Url;

use crate::errors::{Error, ErrorKind};
use crate::htmlscan::{Scanner, TokenType};
use crate::parse::parse_i64_exact;
use crate::types::GalleryPageThumb;

static NUM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Showing 1 - (\d+) of ([\d,]+) images?").expect("valid regex"));

/// Parses the inline style ExHentai uses to place a page thumbnail inside its
/// sprite, for example
/// `width:200px;height:282px;background:transparent url(https://...webp) -0px 0 no-repeat`.
static PAGE_THUMB_STYLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"width:(\d+)px;height:(\d+)px;background:[^;]*url\(([^)]+)\)\s*(-?\d+)px\s*(-?\d+)")
        .expect("valid thumb regex")
});

/// Extracts the `.gpc` image total, the page links under `#gdt` and their
/// sprite thumbnail geometry in one streaming pass.
pub fn parse_gallery_document(data: &[u8]) -> (i64, Vec<String>, Vec<GalleryPageThumb>) {
    let (total, urls, thumbs, _, _) = parse_gallery_document_detailed(data);
    (total, urls, thumbs)
}

/// [`parse_gallery_document`] with explicit error reporting for empty input
/// and tokenizer failures.
pub fn parse_gallery_document_with_error(
    data: &[u8],
) -> Result<(i64, Vec<String>, Vec<GalleryPageThumb>), Error> {
    let (total, urls, thumbs, _, err) = parse_gallery_document_detailed(data);
    match err {
        Some(err) => Err(err),
        None => Ok((total, urls, thumbs)),
    }
}

pub(crate) fn parse_gallery_document_detailed(
    data: &[u8],
) -> (i64, Vec<String>, Vec<GalleryPageThumb>, bool, Option<Error>) {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return (
            0,
            Vec::new(),
            Vec::new(),
            false,
            Some(Error::parse_kind(
                "gallery pages",
                ErrorKind::EmptyInput,
                "",
            )),
        );
    }

    let mut s = Scanner::new_filtered(data, &["id", "class", "href", "style"]);
    let mut gpc = String::new();
    let mut page_urls: Vec<String> = Vec::new();
    let mut thumbnails: Vec<GalleryPageThumb> = Vec::new();
    let mut saw_gdt = false;
    let mut gdt_depth: i64 = 0;
    let mut gpc_seen = false;
    let mut anchor_active = false;
    let mut anchor_depth: i64 = 0;
    let mut anchor_style = String::new();
    let mut anchor_has_thumb = false;

    while s.next() {
        let tok = s.token().clone();
        match tok.token_type {
            TokenType::StartTag | TokenType::SelfClosingTag => {
                if tok.id() == "gdt" {
                    saw_gdt = true;
                    if gdt_depth == 0 {
                        gdt_depth = s.depth() as i64;
                    }
                }
                if tok.tag == "a" && s.parent_id_is("gdt") {
                    if anchor_active {
                        push_thumb(&mut thumbnails, anchor_has_thumb, &anchor_style);
                        anchor_active = false;
                    }
                    let href = tok.attr("href").unwrap_or_default();
                    if href.is_empty() {
                        continue;
                    }
                    page_urls.push(href);
                    anchor_active = true;
                    anchor_depth = s.depth() as i64;
                    anchor_style.clear();
                    anchor_has_thumb = false;
                    continue;
                }
                if anchor_active && tok.tag == "div" && !anchor_has_thumb {
                    if let Some(style) = tok.attr("style") {
                        anchor_style = style;
                        anchor_has_thumb = true;
                    }
                }
                if tok.class_has("gpc") {
                    gpc.clear();
                    gpc_seen = true;
                }
            }
            TokenType::EndTag => {
                let closing_depth = s.depth() as i64 + 1;
                if anchor_active && tok.tag == "a" && closing_depth == anchor_depth {
                    push_thumb(&mut thumbnails, anchor_has_thumb, &anchor_style);
                    anchor_active = false;
                }
                if gdt_depth != 0 && closing_depth == gdt_depth {
                    if anchor_active {
                        push_thumb(&mut thumbnails, anchor_has_thumb, &anchor_style);
                        anchor_active = false;
                    }
                    gdt_depth = 0;
                    if gpc_seen {
                        break;
                    }
                }
                if tok.tag == "body" || tok.tag == "html" {
                    break;
                }
            }
            TokenType::Text => {
                if s.in_class("gpc") {
                    gpc.push_str(&tok.text);
                }
            }
        }
    }
    if anchor_active {
        push_thumb(&mut thumbnails, anchor_has_thumb, &anchor_style);
    }
    if let Some(scan_err) = s.err() {
        return (
            0,
            Vec::new(),
            Vec::new(),
            saw_gdt,
            Some(Error::parse_wrap("gallery pages", scan_err)),
        );
    }

    let mut total = 0i64;
    if let Some(m) = NUM_RE.captures(&gpc) {
        if let Some(m2) = m.get(2) {
            let raw = m2.as_str().replace(',', "");
            total = parse_i64_exact(&raw).unwrap_or(0);
        }
    }
    (total, page_urls, thumbnails, saw_gdt, None)
}

fn push_thumb(thumbnails: &mut Vec<GalleryPageThumb>, has_thumb: bool, style: &str) {
    let mut thumb = GalleryPageThumb::default();
    if has_thumb {
        if let Some(m) = PAGE_THUMB_STYLE_RE.captures(style) {
            if m.len() >= 6 {
                let w = parse_i64_exact(m.get(1).map(|c| c.as_str()).unwrap_or("")).unwrap_or(0);
                let h = parse_i64_exact(m.get(2).map(|c| c.as_str()).unwrap_or("")).unwrap_or(0);
                let pos_x =
                    parse_i64_exact(m.get(4).map(|c| c.as_str()).unwrap_or("")).unwrap_or(0);
                let pos_y =
                    parse_i64_exact(m.get(5).map(|c| c.as_str()).unwrap_or("")).unwrap_or(0);
                thumb = GalleryPageThumb {
                    sprite_url: m.get(3).map(|c| c.as_str()).unwrap_or("").to_string(),
                    x: -pos_x,
                    y: -pos_y,
                    width: w,
                    height: h,
                };
            }
        }
    }
    thumbnails.push(thumb);
}

/// Collects gallery page links and their sprite thumbnail geometry from a
/// gallery document.
pub fn extract_gallery_pages(data: &[u8]) -> (Vec<String>, Vec<GalleryPageThumb>) {
    let (_, page_urls, thumbnails) = parse_gallery_document(data);
    (page_urls, thumbnails)
}

/// Parses the total image count from the `.gpc` counter.
pub fn gallery_total_images(data: &[u8]) -> i64 {
    let (total, _, _) = parse_gallery_document(data);
    total
}

/// Extracts the gallery id from an ExHentai page URL of the form
/// `https://exhentai.org/s/<hash>/<gallery-id>-<page>`.
pub fn page_url_gallery_id(raw_url: &str) -> Option<i64> {
    if raw_url.trim().is_empty() {
        return None;
    }
    let path = match Url::parse(raw_url) {
        Ok(u) => u.path().to_string(),
        Err(_) => {
            let without_tail = raw_url.split(['?', '#']).next().unwrap_or("");
            if without_tail.is_empty() {
                return None;
            }
            without_tail.to_string()
        }
    };
    let seg = match path.rfind('/') {
        Some(i) => &path[i + 1..],
        None => path.as_str(),
    };
    let dash = seg.rfind('-')?;
    if dash == 0 {
        return None;
    }
    let id = parse_i64_exact(&seg[..dash])?;
    if id <= 0 {
        return None;
    }
    Some(id)
}
