//! Streaming parser for the authenticated `/mytags` page.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::errors::{Error, ErrorKind};
use crate::htmlscan::{Scanner, Token, TokenType};
use crate::parse::parse_i64_exact;
use crate::types::{MyTagsSnapshot, UserTag};

static APIUID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"var apiuid = ([0-9]+);").expect("valid apiuid regex"));
static APIKEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"var apikey = "([a-fA-F0-9]+)";"#).expect("valid apikey regex"));

#[derive(Debug, Clone, Default)]
struct UserTagRow {
    id: i64,
    preview_found: bool,
    preview_title: String,
    fallback_set: bool,
    fallback_title: String,
    watch: bool,
    hide: bool,
    color: String,
    color_set: bool,
    weight: i64,
    weight_set: bool,
}

/// Extracts `apiuid`/`apikey`, the active tagset and every usertag row from a
/// My Tags document in one streaming pass.
pub fn parse_my_tags(data: &[u8]) -> Result<MyTagsSnapshot, Error> {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(Error::parse_kind("my tags", ErrorKind::EmptyInput, ""));
    }

    let mut script_text = String::new();
    let mut row: Option<usize> = None;
    let mut row_depth: i64 = 0;
    let mut rows: Vec<UserTagRow> = Vec::new();
    let mut by_id: HashMap<i64, usize> = HashMap::new();
    let mut tagset_set = false;
    let mut tagset_id: i64 = 0;
    let mut tagset_color = String::new();
    let mut color_set = false;
    let mut select_depth: i64 = 0;
    let mut credentials_seen = false;
    let mut saw_tagset_form = false;
    let mut tagset_form_closed = false;
    let mut tagset_form_depth: i64 = 0;
    let mut saw_usertag_form = false;
    let mut usertag_form_closed = false;
    let mut usertag_form_depth: i64 = 0;

    let mut s = Scanner::new_filtered(
        data,
        &[
            "id", "class", "title", "onchange", "selected", "value", "name", "checked",
        ],
    );
    while s.next() {
        let tok: Token = s.token().clone();
        match tok.token_type {
            TokenType::StartTag | TokenType::SelfClosingTag => {
                let id = tok.id();
                if id == "tagset_form" {
                    saw_tagset_form = true;
                    if tagset_form_depth == 0 {
                        tagset_form_depth = s.depth() as i64;
                    }
                }
                if id == "usertag_form" {
                    saw_usertag_form = true;
                    if usertag_form_depth == 0 {
                        usertag_form_depth = s.depth() as i64;
                    }
                }
                if let Some(idx) = row {
                    if tok.class_has("gt") && !rows[idx].fallback_set {
                        rows[idx].fallback_set = true;
                        rows[idx].fallback_title = tok.attr_or("title", "").trim().to_string();
                    }
                }
                match tok.tag.as_str() {
                    "select" if tok.attr_or("onchange", "").starts_with("change_tagset") => {
                        select_depth = s.depth() as i64;
                    }
                    "option" if !tagset_set && select_depth != 0 && tok.has_attr("selected") => {
                        if let Some(v) = parse_i64_exact(&tok.attr_or("value", "1")) {
                            if v > 0 {
                                tagset_set = true;
                                tagset_id = v;
                            }
                        }
                    }
                    "input" if !color_set && tok.attr_or("name", "") == "tagset_color" => {
                        color_set = true;
                        tagset_color = tok.attr_or("value", "").trim().to_string();
                    }
                    _ => {}
                }

                if let Some(id_num) = parse_id_num(&id, "usertag_").filter(|&n| n > 0) {
                    let idx = rows.len();
                    rows.push(UserTagRow {
                        id: id_num,
                        ..UserTagRow::default()
                    });
                    by_id.insert(id_num, idx);
                    row = Some(idx);
                    row_depth = s.depth() as i64;
                } else if let Some(id_num) = parse_id_num(&id, "tagpreview_") {
                    if let Some(&idx) = by_id.get(&id_num) {
                        if !rows[idx].preview_found {
                            rows[idx].preview_found = true;
                            rows[idx].preview_title = tok.attr_or("title", "").trim().to_string();
                        }
                    }
                } else if let Some(id_num) = parse_id_num(&id, "tagwatch_") {
                    if let Some(&idx) = by_id.get(&id_num) {
                        let checked = tok.has_attr("checked");
                        rows[idx].watch = rows[idx].watch || checked;
                    }
                } else if let Some(id_num) = parse_id_num(&id, "taghide_") {
                    if let Some(&idx) = by_id.get(&id_num) {
                        let checked = tok.has_attr("checked");
                        rows[idx].hide = rows[idx].hide || checked;
                    }
                } else if let Some(id_num) = parse_id_num(&id, "tagcolor_") {
                    if let Some(&idx) = by_id.get(&id_num) {
                        if !rows[idx].color_set {
                            rows[idx].color_set = true;
                            rows[idx].color = tok.attr_or("value", "").trim().to_string();
                        }
                    }
                } else if let Some(id_num) = parse_id_num(&id, "tagweight_") {
                    if let Some(&idx) = by_id.get(&id_num) {
                        if !rows[idx].weight_set {
                            rows[idx].weight_set = true;
                            rows[idx].weight = parse_tag_weight(&tok.attr_or("value", ""));
                        }
                    }
                }
            }
            TokenType::Text => {
                if s.in_tag("script") {
                    script_text.push_str(&tok.text);
                }
            }
            TokenType::EndTag => {
                let closing_depth = s.depth() as i64 + 1;
                if tok.tag == "select" && select_depth != 0 && closing_depth == select_depth {
                    select_depth = 0;
                }
                if row.is_some() && tok.tag == "div" && closing_depth == row_depth {
                    row = None;
                    row_depth = 0;
                }
                if tok.tag == "script" && !credentials_seen {
                    credentials_seen =
                        APIUID_RE.is_match(&script_text) && APIKEY_RE.is_match(&script_text);
                }
                if tok.tag == "form" {
                    if saw_tagset_form && !tagset_form_closed && closing_depth == tagset_form_depth
                    {
                        tagset_form_closed = true;
                    }
                    if saw_usertag_form
                        && !usertag_form_closed
                        && closing_depth == usertag_form_depth
                    {
                        usertag_form_closed = true;
                    }
                }
                // Credentials and every tag form are complete: stop scanning
                // immediately instead of tokenizing the rest of the document.
                if credentials_seen
                    && saw_usertag_form
                    && usertag_form_closed
                    && (!saw_tagset_form || tagset_form_closed)
                    && row.is_none()
                {
                    break;
                }
                if tok.tag == "body" || tok.tag == "html" {
                    break;
                }
            }
        }
    }

    if let Some(scan_err) = s.err() {
        return Err(Error::parse_wrap("my tags", scan_err));
    }

    let mut snapshot = MyTagsSnapshot::default();
    if let Some(m) = APIUID_RE.captures(&script_text) {
        if let Some(c) = m.get(1) {
            if let Some(uid) = parse_i64_exact(c.as_str()) {
                snapshot.api_uid = uid;
            }
        }
    }
    if let Some(m) = APIKEY_RE.captures(&script_text) {
        if let Some(c) = m.get(1) {
            snapshot.api_key = c.as_str().to_string();
        }
    }
    if snapshot.api_uid == 0 || snapshot.api_key.is_empty() {
        return Err(Error::new(
            ErrorKind::MissingCredentials,
            "ehentai: mytags page missing apiuid/apikey",
        ));
    }

    snapshot.tagset_id = 1;
    if tagset_set {
        snapshot.tagset_id = tagset_id;
    }
    snapshot.tagset_color = tagset_color;

    for r in &rows {
        let tag_name = if r.preview_found {
            r.preview_title.clone()
        } else {
            r.fallback_title.clone()
        };
        if tag_name.is_empty() {
            continue;
        }
        snapshot.tags.push(UserTag {
            tag_id: r.id,
            tag: tag_name,
            watch: r.watch,
            hide: r.hide,
            color: r.color.clone(),
            weight: r.weight,
        });
    }

    Ok(snapshot)
}

fn parse_id_num(id: &str, prefix: &str) -> Option<i64> {
    let suffix = id.strip_prefix(prefix)?;
    parse_i64_exact(suffix)
}

/// Converts the My Tags weight input to an integer; empty or malformed input
/// means 0.
fn parse_tag_weight(raw: &str) -> i64 {
    raw.trim().parse::<i64>().unwrap_or(0)
}
