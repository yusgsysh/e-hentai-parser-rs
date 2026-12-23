//! Streaming parsers for gallery torrents and torrent information pages.

use crate::errors::{Error, ErrorKind};
use crate::htmlscan::{Scanner, TokenType};
use crate::types::{GalleryTorrent, TorrentInfo};

fn parse_loose_int(raw: &str) -> i64 {
    raw.trim().parse::<i64>().unwrap_or(0)
}

/// Extracts each torrent block from the gallery-torrents page in one
/// streaming pass.
pub fn parse_gallery_torrents(data: &[u8]) -> Vec<GalleryTorrent> {
    let (torrents, _, _) = parse_gallery_torrents_document(data);
    torrents
}

/// [`parse_gallery_torrents`] with explicit error reporting for empty input,
/// tokenizer failures and a missing `#torrentinfo` container.
pub fn parse_gallery_torrents_with_error(data: &[u8]) -> Result<Vec<GalleryTorrent>, Error> {
    let (torrents, saw_marker, err) = parse_gallery_torrents_document(data);
    if let Some(err) = err {
        return Err(err);
    }
    if !saw_marker {
        return Err(Error::parse_kind(
            "gallery torrents",
            ErrorKind::Parse,
            "torrentinfo container not found",
        ));
    }
    Ok(torrents)
}

struct TorrentsState {
    torrents: Vec<GalleryTorrent>,
    block: Option<GalleryTorrent>,
    block_depth: i64,
    td_depth: i64,
    td_text: String,
    span_depth: i64,
    span_seen: bool,
    span_text: String,
    link_depth: i64,
    link_text: String,
    link_found: bool,
}

impl TorrentsState {
    fn new() -> Self {
        Self {
            torrents: Vec::new(),
            block: None,
            block_depth: 0,
            td_depth: 0,
            td_text: String::new(),
            span_depth: 0,
            span_seen: false,
            span_text: String::new(),
            link_depth: 0,
            link_text: String::new(),
            link_found: false,
        }
    }

    fn finish_block(&mut self) {
        if let Some(block) = self.block.take() {
            if !block.gtid.is_empty() {
                self.torrents.push(block);
            }
        }
        self.block_depth = 0;
        self.td_depth = 0;
        self.span_depth = 0;
        self.span_seen = false;
        self.span_text.clear();
        self.td_text.clear();
        self.link_depth = 0;
        self.link_found = false;
        self.link_text.clear();
    }
}

pub(crate) fn parse_gallery_torrents_document(
    data: &[u8],
) -> (Vec<GalleryTorrent>, bool, Option<Error>) {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return (
            Vec::new(),
            false,
            Some(Error::parse_kind(
                "gallery torrents",
                ErrorKind::EmptyInput,
                "",
            )),
        );
    }
    let mut saw_marker = false;
    let mut container_depth: i64 = 0;
    let mut st = TorrentsState::new();
    let mut s = Scanner::new_filtered(data, &["id", "href", "name", "value"]);

    while s.next() {
        let tok = s.token().clone();
        match tok.token_type {
            TokenType::StartTag | TokenType::SelfClosingTag => {
                if tok.id() == "torrentinfo" {
                    saw_marker = true;
                    if container_depth == 0 {
                        container_depth = s.depth() as i64;
                    }
                }
                if tok.tag == "div" && s.in_id("torrentinfo") && s.parent_is("form") {
                    st.finish_block();
                    st.block = Some(GalleryTorrent::default());
                    st.block_depth = s.depth() as i64;
                    continue;
                }
                if st.block.is_none() {
                    continue;
                }
                match tok.tag.as_str() {
                    "input" => {
                        if let Some(block) = st.block.as_mut() {
                            if block.gtid.is_empty() && tok.attr_or("name", "") == "gtid" {
                                block.gtid = tok.attr_or("value", "").trim().to_string();
                            }
                        }
                    }
                    "td" => {
                        st.td_depth = s.depth() as i64;
                        st.td_text.clear();
                        st.span_depth = 0;
                        st.span_seen = false;
                        st.span_text.clear();
                    }
                    "span" => {
                        if st.td_depth != 0 && !st.span_seen {
                            st.span_seen = true;
                            st.span_depth = s.depth() as i64;
                            st.span_text.clear();
                        }
                    }
                    "a" if !st.link_found => {
                        if let Some(href) = tok.attr("href") {
                            if href.contains("/torrent/") {
                                st.link_found = true;
                                st.link_depth = s.depth() as i64;
                                st.link_text.clear();
                                if let Some(block) = st.block.as_mut() {
                                    block.download_url = href.trim().to_string();
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            TokenType::Text => {
                if st.block.is_none() {
                    continue;
                }
                let text = tok.text.as_str();
                if st.td_depth != 0 {
                    st.td_text.push_str(text);
                    if st.span_depth != 0 {
                        st.span_text.push_str(text);
                    }
                }
                if st.link_depth != 0 {
                    st.link_text.push_str(text);
                }
            }
            TokenType::EndTag => {
                let closing_depth = s.depth() as i64 + 1;
                if st.block.is_some() {
                    if tok.tag == "span" && st.span_depth != 0 && closing_depth == st.span_depth {
                        st.span_depth = 0;
                    }
                    if tok.tag == "td" && st.td_depth != 0 && closing_depth == st.td_depth {
                        let label = st.span_text.trim().to_string();
                        let trimmed = st.td_text.trim();
                        let value = trimmed
                            .strip_prefix(&label)
                            .unwrap_or(trimmed)
                            .trim()
                            .to_string();
                        if let Some(block) = st.block.as_mut() {
                            match label.as_str() {
                                "Posted:" => block.posted = value,
                                "Size:" => block.size = value,
                                "Seeds:" => block.seeds = parse_loose_int(&value),
                                "Peers:" => block.peers = parse_loose_int(&value),
                                "Downloads:" => block.downloads = parse_loose_int(&value),
                                "Uploader:" => block.uploader = value,
                                _ => {}
                            }
                        }
                        st.td_depth = 0;
                    }
                    if tok.tag == "a" && st.link_depth != 0 && closing_depth == st.link_depth {
                        if let Some(block) = st.block.as_mut() {
                            block.name = st.link_text.trim().to_string();
                        }
                        st.link_depth = 0;
                    }
                    if tok.tag == "div" && st.block_depth != 0 && closing_depth == st.block_depth {
                        st.finish_block();
                    }
                }
                if container_depth != 0 && closing_depth == container_depth {
                    st.finish_block();
                    break;
                }
                if tok.tag == "body" || tok.tag == "html" {
                    st.finish_block();
                    break;
                }
            }
        }
    }
    st.finish_block();
    if let Some(scan_err) = s.err() {
        return (
            Vec::new(),
            saw_marker,
            Some(Error::parse_wrap("gallery torrents", scan_err)),
        );
    }
    (st.torrents, saw_marker, None)
}

/// Extracts the Information view from its response document in one streaming
/// pass.
pub fn parse_gallery_torrent_info(data: &[u8]) -> TorrentInfo {
    let (result, _, _) = parse_gallery_torrent_info_document(data);
    result
}

/// [`parse_gallery_torrent_info`] with explicit error reporting for empty
/// input and tokenizer failures.
pub fn parse_gallery_torrent_info_with_error(data: &[u8]) -> Result<TorrentInfo, Error> {
    let (result, _, err) = parse_gallery_torrent_info_document(data);
    match err {
        Some(err) => Err(err),
        None => Ok(result),
    }
}

fn finish_anchor(
    result: &mut TorrentInfo,
    anchor_active: &mut bool,
    anchor_href: &str,
    anchor_text: &mut String,
) {
    if !*anchor_active {
        return;
    }
    if anchor_href.contains("/torrent/") {
        match anchor_text.trim() {
            "Personalized Torrent" => {
                result.personalized_url = anchor_href.to_string();
                result.info.personalized = true;
            }
            "Redistributable Torrent" => {
                result.redistributable_url = anchor_href.to_string();
            }
            _ => {}
        }
    }
    *anchor_active = false;
    anchor_text.clear();
}

pub(crate) fn parse_gallery_torrent_info_document(
    data: &[u8],
) -> (TorrentInfo, bool, Option<Error>) {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return (
            TorrentInfo::default(),
            false,
            Some(Error::parse_kind("torrent info", ErrorKind::EmptyInput, "")),
        );
    }
    let mut result = TorrentInfo::default();
    let mut saw_marker = false;
    let mut container_depth: i64 = 0;
    let mut comments = String::new();
    let mut tr_depth: i64 = 0;
    let mut td_depth: i64 = 0;
    let mut td_text = String::new();
    let mut cells: Vec<String> = Vec::new();
    let mut anchor_depth: i64 = 0;
    let mut anchor_href = String::new();
    let mut anchor_text = String::new();
    let mut anchor_active = false;

    let mut s = Scanner::new_filtered(data, &["id", "href"]);
    while s.next() {
        let tok = s.token().clone();
        match tok.token_type {
            TokenType::StartTag | TokenType::SelfClosingTag => {
                if tok.id() == "ett" {
                    saw_marker = true;
                }
                if tok.id() == "torrentinfo" && container_depth == 0 {
                    container_depth = s.depth() as i64;
                }
                match tok.tag.as_str() {
                    "tr" => {
                        if s.in_id("ett") {
                            tr_depth = s.depth() as i64;
                            cells.clear();
                        }
                    }
                    "td" => {
                        if tr_depth != 0 {
                            td_depth = s.depth() as i64;
                            td_text.clear();
                        }
                    }
                    "a" => {
                        finish_anchor(
                            &mut result,
                            &mut anchor_active,
                            &anchor_href,
                            &mut anchor_text,
                        );
                        anchor_active = true;
                        anchor_depth = s.depth() as i64;
                        anchor_href = tok.attr("href").unwrap_or_default();
                        anchor_text.clear();
                    }
                    _ => {}
                }
            }
            TokenType::Text => {
                if s.in_id("etd") {
                    comments.push_str(&tok.text);
                }
                if td_depth != 0 {
                    td_text.push_str(&tok.text);
                }
                if anchor_active {
                    anchor_text.push_str(&tok.text);
                }
            }
            TokenType::EndTag => {
                let closing_depth = s.depth() as i64 + 1;
                if tok.tag == "td" && td_depth != 0 && closing_depth == td_depth {
                    cells.push(td_text.clone());
                    td_depth = 0;
                }
                if tok.tag == "a" && anchor_active && closing_depth == anchor_depth {
                    finish_anchor(
                        &mut result,
                        &mut anchor_active,
                        &anchor_href,
                        &mut anchor_text,
                    );
                }
                if tok.tag == "tr" && tr_depth != 0 && closing_depth == tr_depth {
                    let mut i = 0usize;
                    while i + 1 < cells.len() {
                        let label = cells[i].trim();
                        let value = cells[i + 1].trim();
                        match label {
                            "Posted" => result.info.posted = value.to_string(),
                            "Seeds" => result.info.seeds = parse_loose_int(value),
                            "Uploader" => result.info.uploader = value.to_string(),
                            "DLers" => result.info.dlers = parse_loose_int(value),
                            "Size" => result.info.size = value.to_string(),
                            "Completes" => result.info.completes = parse_loose_int(value),
                            _ => {}
                        }
                        i += 2;
                    }
                    tr_depth = 0;
                }
                if container_depth != 0 && closing_depth == container_depth {
                    finish_anchor(
                        &mut result,
                        &mut anchor_active,
                        &anchor_href,
                        &mut anchor_text,
                    );
                    break;
                }
                if tok.tag == "body" || tok.tag == "html" {
                    finish_anchor(
                        &mut result,
                        &mut anchor_active,
                        &anchor_href,
                        &mut anchor_text,
                    );
                    break;
                }
            }
        }
    }
    finish_anchor(
        &mut result,
        &mut anchor_active,
        &anchor_href,
        &mut anchor_text,
    );
    if let Some(scan_err) = s.err() {
        return (
            TorrentInfo::default(),
            saw_marker,
            Some(Error::parse_wrap("torrent info", scan_err)),
        );
    }
    result.info.comments = comments.trim().to_string();
    (result, saw_marker, None)
}
