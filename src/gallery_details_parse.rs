//! Streaming parser for an E-Hentai / ExHentai gallery detail page.

use std::sync::LazyLock;

use regex::Regex;

use crate::errors::{Error, ErrorKind};
use crate::htmlscan::{Scanner, Token, TokenType};
use crate::parse::{parse_gallery_url, parse_i64_exact, parse_suffix_count};
use crate::types::{DetailClass, GalleryDetail, TagItem};

const IP_BANNED_MARKER: &str = "This IP address has been temporarily banned";

static COVER_URL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"url\(([^)]+)\)").expect("valid cover regex"));
static TORRENT_COUNT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Torrent Download \((\d+)\)").expect("valid torrent count regex"));

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DetailMeta {
    pub saw_marker: bool,
}

/// Tracks the "Torrent Download (N)" anchor across tokens. On live pages it
/// sits in `gd5`, after the gallery metadata and tag list.
fn observe_torrent_token(
    scanner: &Scanner<'_>,
    tok: &Token,
    torrent_dep: &mut i64,
    torrent_buf: &mut String,
    torrent_count: &mut i64,
) {
    match tok.token_type {
        TokenType::StartTag | TokenType::SelfClosingTag => {
            let onclick = tok.attr("onclick").unwrap_or_default();
            if tok.tag == "a"
                && !onclick.is_empty()
                && onclick.contains("gallerytorrents.php")
                && *torrent_dep == 0
            {
                *torrent_dep = scanner.depth() as i64;
                torrent_buf.clear();
            }
        }
        TokenType::Text => {
            if *torrent_dep != 0 {
                torrent_buf.push_str(&tok.text);
            }
        }
        TokenType::EndTag => {
            let closing_depth = scanner.depth() as i64 + 1;
            if *torrent_dep != 0 && tok.tag == "a" && closing_depth == *torrent_dep {
                if let Some(m) = TORRENT_COUNT_RE.captures(torrent_buf) {
                    if let Some(c) = m.get(1) {
                        *torrent_count = parse_i64_exact(c.as_str()).unwrap_or(0);
                    }
                }
                *torrent_dep = 0;
            }
        }
    }
}

/// Tokenizes `data` once and extracts every field the gallery details
/// endpoint exposes.
pub fn parse_gallery_detail(gallery_url: &str, data: &[u8]) -> (GalleryDetail, DetailClass) {
    let (detail, class, _, _) = parse_gallery_detail_document(gallery_url, data);
    (detail, class)
}

/// [`parse_gallery_detail`] with explicit error reporting for empty input and
/// tokenizer failures.
pub fn parse_gallery_detail_with_error(
    gallery_url: &str,
    data: &[u8],
) -> Result<(GalleryDetail, DetailClass), Error> {
    let (detail, class, _, err) = parse_gallery_detail_document(gallery_url, data);
    match err {
        Some(err) => Err(err),
        None => Ok((detail, class)),
    }
}

pub(crate) fn parse_gallery_detail_document(
    gallery_url: &str,
    data: &[u8],
) -> (GalleryDetail, DetailClass, DetailMeta, Option<Error>) {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return (
            GalleryDetail::default(),
            DetailClass::SadPanda,
            DetailMeta::default(),
            Some(Error::parse_kind(
                "gallery detail",
                ErrorKind::EmptyInput,
                "",
            )),
        );
    }

    let mut s = Scanner::new_filtered(data, &["id", "class", "style", "onclick"]);

    let mut title = String::new();
    let mut title_jpn = String::new();
    let mut category = String::new();
    let mut uploader = String::new();
    let mut cover = String::new();

    let mut gdd_cells: [String; 7] = std::array::from_fn(|_| String::new());
    let mut gdd_no_span: [String; 7] = std::array::from_fn(|_| String::new());
    let mut gdd_span: [String; 7] = std::array::from_fn(|_| String::new());
    let mut cell_count = 0usize;
    let mut cell_depth: i64 = 0;
    let mut cell_full = String::new();
    let mut cell_plain = String::new();
    let mut span_depth: i64 = 0;
    let mut gdc_div_div: i64 = 0;
    let mut gdn_anchor: i64 = 0;
    let mut in_tag_list = false;
    let mut tag_list_dep: i64 = 0;
    let mut tag_list_tag = String::new();
    let mut td_index: i64 = 0;
    let mut ns = String::new();
    let mut anchor_buf = String::new();
    let mut anchor_dep: i64 = 0;
    let mut torrent_dep: i64 = 0;
    let mut torrent_buf = String::new();
    let mut rating_buf = String::new();
    let mut rating_cnt = String::new();
    let mut span_buf = String::new();
    let mut tags: Vec<TagItem> = Vec::new();
    let mut torrent_count: i64 = 0;
    let mut head_text = false;
    let mut body_text = false;
    let mut ip_banned = false;
    let mut body_scan = String::new();
    let mut meta = DetailMeta::default();
    let mut sealed = false;

    while s.next() {
        let tok: Token = s.token().clone();
        observe_torrent_token(
            &s,
            &tok,
            &mut torrent_dep,
            &mut torrent_buf,
            &mut torrent_count,
        );
        if sealed {
            if tok.token_type == TokenType::EndTag && (tok.tag == "body" || tok.tag == "html") {
                break;
            }
            continue;
        }
        match tok.token_type {
            TokenType::StartTag | TokenType::SelfClosingTag => {
                let tag = tok.tag.as_str();
                let id = tok.id();
                let class = tok.class();
                let style = tok.attr("style").unwrap_or_default();
                if matches!(id.as_str(), "gn" | "gj" | "gdd" | "gdc" | "gd1") {
                    meta.saw_marker = true;
                }

                let depth = s.depth() as i64;
                if tag == "div" && s.parent_id_is("gd1") {
                    if let Some(m) = COVER_URL_RE.captures(&style) {
                        if let Some(url) = m.get(1) {
                            cover = url.as_str().to_string();
                        }
                    }
                } else if tag == "div" && s.parent_id_is("gdc") {
                    gdc_div_div = depth;
                } else if tag == "a" && s.parent_id_is("gdn") && gdn_anchor == 0 {
                    gdn_anchor = depth;
                } else if tag == "td"
                    && crate::htmlscan::has_class(&class, "gdt2")
                    && s.in_id("gdd")
                    && s.in_tag("table")
                {
                    if cell_depth == 0 {
                        cell_depth = depth;
                        cell_full.clear();
                        cell_plain.clear();
                        span_buf.clear();
                        span_depth = 0;
                    }
                } else if tag == "span" && cell_depth != 0 && span_depth == 0 {
                    span_depth = depth;
                } else if id == "taglist" {
                    in_tag_list = true;
                    tag_list_dep = depth;
                    tag_list_tag = tag.to_string();
                } else if tag == "tr" && in_tag_list && s.in_tag("table") {
                    td_index = 0;
                    ns.clear();
                    anchor_dep = 0;
                } else if tag == "td" && in_tag_list && s.in_tag("table") {
                    td_index += 1;
                } else if tag == "a" && in_tag_list && td_index >= 2 && anchor_dep == 0 {
                    anchor_dep = depth;
                    anchor_buf.clear();
                }

                match id.as_str() {
                    "gn" => title.clear(),
                    "gj" => title_jpn.clear(),
                    "gdc" => category.clear(),
                    "gdn" => uploader.clear(),
                    "rating_count" => rating_cnt.clear(),
                    "rating_label" => rating_buf.clear(),
                    _ => {}
                }
            }
            TokenType::Text => {
                let text = tok.text.as_str();
                if !text.trim().is_empty() {
                    if s.in_tag("head") {
                        head_text = true;
                    }
                    if s.in_tag("body") {
                        body_text = true;
                    }
                }
                if s.in_tag("body") && !ip_banned {
                    body_scan.push_str(text);
                    if body_scan.contains(IP_BANNED_MARKER) {
                        ip_banned = true;
                        body_scan.clear();
                    } else if body_scan.len() > 256 {
                        // Keep a short suffix so a marker split across
                        // tokenizer chunks is still detected.
                        let mut cut = body_scan.len() - 128;
                        while !body_scan.is_char_boundary(cut) {
                            cut += 1;
                        }
                        body_scan.drain(..cut);
                    }
                }
                if s.in_id("gn") {
                    title.push_str(text);
                }
                if s.in_id("gj") {
                    title_jpn.push_str(text);
                }
                if gdc_div_div != 0 {
                    category.push_str(text);
                }
                if gdn_anchor != 0 {
                    uploader.push_str(text);
                }
                if s.in_id("rating_count") {
                    rating_cnt.push_str(text);
                }
                if s.in_id("rating_label") {
                    rating_buf.push_str(text);
                }
                if cell_depth != 0 {
                    cell_full.push_str(text);
                    if span_depth == 0 {
                        cell_plain.push_str(text);
                    } else {
                        span_buf.push_str(text);
                    }
                }
                if in_tag_list {
                    if td_index == 1 {
                        ns.push_str(text);
                    } else if td_index >= 2 && anchor_dep != 0 {
                        anchor_buf.push_str(text);
                    }
                }
            }
            TokenType::EndTag => {
                let tag = tok.tag.as_str();
                let closing_depth = s.depth() as i64 + 1;

                if cell_depth != 0 && tag == "td" && closing_depth == cell_depth {
                    if cell_count < gdd_cells.len() {
                        gdd_cells[cell_count] = cell_full.clone();
                        gdd_no_span[cell_count] = cell_plain.clone();
                        gdd_span[cell_count] = span_buf.clone();
                        cell_count += 1;
                    }
                    cell_depth = 0;
                    span_depth = 0;
                }
                if span_depth != 0 && tag == "span" && closing_depth == span_depth {
                    span_depth = 0;
                }
                if anchor_dep != 0 && tag == "a" && closing_depth == anchor_dep {
                    if !anchor_buf.is_empty() {
                        let namespace = ns.strip_suffix(':').unwrap_or(&ns).to_string();
                        tags.push(TagItem {
                            namespace,
                            name: anchor_buf.clone(),
                        });
                    }
                    anchor_dep = 0;
                }
                if gdc_div_div != 0 && tag == "div" && closing_depth == gdc_div_div {
                    gdc_div_div = 0;
                }
                if gdn_anchor != 0 && tag == "a" && closing_depth == gdn_anchor {
                    gdn_anchor = 0;
                }
                if tag == "tr" && in_tag_list {
                    td_index = 0;
                    ns.clear();
                }
                if in_tag_list && tag == tag_list_tag.as_str() && closing_depth == tag_list_dep {
                    in_tag_list = false;
                    tag_list_dep = 0;
                    tag_list_tag.clear();
                    // Every metadata row and the tag list have been captured.
                    // Keep scanning for the torrent link in `gd5`, but ignore
                    // any later field elements.
                    if cell_count >= gdd_cells.len() {
                        sealed = true;
                    }
                }
                if tag == "body" || tag == "html" {
                    break;
                }
            }
        }
    }

    if let Some(scan_err) = s.err() {
        return (
            GalleryDetail::default(),
            DetailClass::ParseError,
            meta,
            Some(Error::parse_wrap("gallery detail", scan_err)),
        );
    }

    let posted = gdd_cells[0].clone();
    let parent = parse_i64_exact(&gdd_cells[1]).unwrap_or(0);
    let visible = gdd_cells[2].clone();
    let language = gdd_no_span[3].trim().to_string();
    let translated = gdd_span[3].clone();
    let file_size = gdd_cells[4].clone();
    let length = parse_suffix_count(&gdd_cells[5], "page");
    let favorited = parse_suffix_count(&gdd_cells[6], "time");
    let rating_count = parse_i64_exact(rating_cnt.trim()).unwrap_or(0);
    let rating_text = rating_buf.strip_prefix("Average: ").unwrap_or(&rating_buf);
    let rating = rating_text.trim().parse::<f64>().unwrap_or(0.0);

    let mut domain = String::new();
    if gallery_url.contains("exhentai.org") {
        domain = "exhentai.org".to_string();
    } else if gallery_url.contains("e-hentai.org") {
        domain = "e-hentai.org".to_string();
    }
    let mut gid_str = String::new();
    let mut token_str = String::new();
    let (parsed_domain, parsed_gid, parsed_token) = parse_gallery_url(gallery_url);
    if !parsed_domain.is_empty() {
        domain = parsed_domain;
        gid_str = parsed_gid;
        token_str = parsed_token;
    }
    let gid = parse_i64_exact(&gid_str).unwrap_or(0);

    let class = if !head_text && !body_text {
        DetailClass::SadPanda
    } else if ip_banned {
        DetailClass::IPBanned
    } else {
        DetailClass::Ok
    };

    let detail = GalleryDetail {
        domain,
        gallery_id: gid,
        token: token_str,
        cover,
        title,
        title_jpn,
        cat: category,
        uploader,
        posted,
        parent,
        visible,
        language,
        translated,
        file_size,
        length,
        favorited,
        rating_count,
        rating,
        torrent_count,
        tags,
    };

    (detail, class, meta, None)
}
