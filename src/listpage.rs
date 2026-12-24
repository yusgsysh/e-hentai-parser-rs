//! Streaming parser shared by gallery listing and search pages.

use std::sync::LazyLock;

use regex::Regex;

use crate::errors::{Error, ErrorKind};
use crate::htmlscan::{Scanner, Token, TokenType};
use crate::parse::{parse_gallery_url, parse_i64_exact, parse_stars};
use crate::types::{ListPage, ListingNav, SearchResult};

static FOUND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Found(?: about)? ([0-9,]+)\+? results?").expect("valid regex"));
static FOUND_THOUSANDS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Found thousands of results").expect("valid regex"));

const VARIANT_ORDER: [Variant; 4] = [
    Variant::Compact,
    Variant::Thumbnail,
    Variant::Extended,
    Variant::Plain,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
    None = 0,
    Compact = 1,
    Thumbnail = 2,
    Extended = 3,
    Plain = 4,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ListPageScan {
    pub(crate) results: [Vec<SearchResult>; 5],
    pub(crate) rows: [usize; 5],
    pub(crate) nav: ListingNav,
    pub(crate) next_url: String,
    pub(crate) search_total: i64,
    pub(crate) search_total_ok: bool,
    pub(crate) no_hits: String,
    pub(crate) search_text_found: bool,
    pub(crate) saw_result_table: bool,
    pub(crate) err: Option<Error>,
}

impl ListPageScan {
    fn new() -> Self {
        Self::default()
    }

    /// Returns the result list of the first table layout that had rows,
    /// matching the selector order (`#gltc`, `#gltm`, `#glte`, then the search
    /// fallback table). A table with rows but no valid entries still wins and
    /// yields an empty vector.
    pub(crate) fn selected(&self) -> Option<Vec<SearchResult>> {
        for v in VARIANT_ORDER {
            if self.rows[v as usize] == 0 {
                continue;
            }
            return Some(self.results[v as usize].clone());
        }
        None
    }
}

#[derive(Debug, Clone, Default)]
struct DivCapture {
    depth: i64,
    order: i64,
    b: String,
}

#[derive(Debug, Clone)]
struct ListRow {
    variant: Variant,
    table_depth: i64,
    depth: i64,

    has_cover: bool,
    has_info: bool,
    has_name: bool,

    g_url: String,
    cat: String,
    title: String,
    cover: String,
    up_time: String,
    pages_str: String,
    stars: String,
    uploader: String,
    uploader_set: bool,
    uploader_depth: i64,

    tags: Vec<String>,

    cell: String,
    cell_depth: i64,
    direct_divs: i64,
    first_div_depth: i64,
    div_order: i64,

    div_caps: Vec<DivCapture>,
    div_texts: Vec<(i64, String)>,
    tag_caps: Vec<DivCapture>,
    tag_titles: Vec<String>,
    tag_order: Vec<i64>,
}

impl ListRow {
    fn new(variant: Variant, table_depth: i64, depth: i64) -> Self {
        Self {
            variant,
            table_depth,
            depth,
            has_cover: false,
            has_info: false,
            has_name: false,
            g_url: String::new(),
            cat: String::new(),
            title: String::new(),
            cover: String::new(),
            up_time: String::new(),
            pages_str: String::new(),
            stars: String::new(),
            uploader: String::new(),
            uploader_set: false,
            uploader_depth: 0,
            tags: Vec::new(),
            cell: String::new(),
            cell_depth: 0,
            direct_divs: 0,
            first_div_depth: 0,
            div_order: 0,
            div_caps: Vec::new(),
            div_texts: Vec::new(),
            tag_caps: Vec::new(),
            tag_titles: Vec::new(),
            tag_order: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct TableFrame {
    depth: i64,
    variant: Variant,
}

#[derive(Debug, Clone, Default)]
struct AnchorState {
    active: bool,
    depth: i64,
    href: String,
    id: String,
    rel: String,
    text: String,
}

fn finish_list_anchor(
    anchor: &mut AnchorState,
    unext: &mut String,
    dnext: &mut String,
    rel_next: &mut String,
    label_next: &mut String,
) {
    if !anchor.active {
        return;
    }
    if !anchor.href.is_empty() {
        if anchor.id == "unext" && unext.is_empty() {
            *unext = anchor.href.clone();
        } else if anchor.id == "dnext" && dnext.is_empty() {
            *dnext = anchor.href.clone();
        } else if anchor.rel == "next" && rel_next.is_empty() {
            *rel_next = anchor.href.clone();
        }
        if label_next.is_empty() && anchor.text == "Next >" {
            *label_next = anchor.href.clone();
        }
    }
    anchor.active = false;
    anchor.text.clear();
}

fn close_div_caps(row: &mut Option<ListRow>, depth: i64) {
    let Some(r) = row.as_mut() else {
        return;
    };
    while r.div_caps.last().is_some_and(|c| c.depth > depth) {
        if let Some(c) = r.div_caps.pop() {
            r.div_texts.push((c.order, c.b));
        }
    }
    while r.tag_caps.last().is_some_and(|c| c.depth > depth) {
        if let Some(c) = r.tag_caps.pop() {
            let title = r.tag_titles.pop().unwrap_or_default();
            r.tag_order.push(c.order);
            r.tags.push(tag_text(&title, &c.b));
        }
    }
}

fn tag_text(title: &str, text: &str) -> String {
    if !title.is_empty() {
        title.to_string()
    } else {
        text.to_string()
    }
}

fn finish_row(p: &mut ListPageScan, row: &mut Option<ListRow>) {
    if row.is_none() {
        return;
    }
    close_div_caps(row, -1);
    let Some(mut r) = row.take() else {
        return;
    };
    if r.variant == Variant::Extended {
        if !r.has_cover || !r.has_info {
            return;
        }
    } else if !r.has_name {
        return;
    }

    r.div_texts.sort_by_key(|(order, _)| *order);
    for (_, text) in &r.div_texts {
        let bytes = text.as_bytes();
        if r.up_time.is_empty() && bytes.len() >= 10 && bytes[4] == b'-' && bytes[7] == b'-' {
            r.up_time = text.clone();
        }
        if text.len() > 6 && text.ends_with(" pages") {
            r.pages_str = text.clone();
        }
    }

    let mut tags = r.tags;
    if r.tag_order.len() == tags.len() {
        let mut ordered: Vec<(i64, String)> = r.tag_order.iter().copied().zip(tags).collect();
        ordered.sort_by_key(|(order, _)| *order);
        tags = ordered
            .into_iter()
            .map(|(_, tag)| tag)
            .filter(|tag| !tag.is_empty())
            .collect();
    } else {
        tags.retain(|tag| !tag.is_empty());
    }

    let pages_str = r.pages_str.strip_suffix(" pages").unwrap_or(&r.pages_str);
    let pages_num = parse_i64_exact(pages_str).unwrap_or(0);
    let (domain, gid_str, token) = parse_gallery_url(&r.g_url);
    let gid_num = parse_i64_exact(&gid_str).unwrap_or(0);
    let rating = parse_stars(&r.stars);
    let variant_idx = r.variant as usize;

    p.results[variant_idx].push(SearchResult {
        domain,
        gallery_id: gid_num,
        token,
        cat: r.cat,
        cover: r.cover,
        posted: r.up_time,
        rating,
        url: r.g_url,
        title: r.title,
        tags,
        uploader: r.uploader,
        pages: pages_num,
    });
}

pub(crate) fn scan_list_page(data: &[u8], search: bool) -> ListPageScan {
    let mut p = ListPageScan::new();
    let mut s = Scanner::new_filtered(
        data,
        &[
            "id", "class", "href", "rel", "style", "title", "data-src", "src",
        ],
    );

    let mut tables: Vec<TableFrame> = Vec::new();
    let mut main_table_closed = false;
    let mut row: Option<ListRow> = None;
    let mut script = String::new();
    let mut ido_depth: i64 = 0;
    let mut ido_child: i64 = 0;
    let mut second_div: i64 = 0;
    let mut no_hits_depth: i64 = 0;
    let mut search_depth: i64 = 0;
    let mut search_text = String::new();
    let mut no_hits_text = String::new();
    let mut anchor = AnchorState::default();
    let mut unext = String::new();
    let mut dnext = String::new();
    let mut rel_next = String::new();
    let mut label_next = String::new();

    while s.next() {
        let tok: Token = s.token().clone();
        match tok.token_type {
            TokenType::StartTag | TokenType::SelfClosingTag => {
                let depth = s.depth() as i64;
                // Track the second direct child div of div.ido for the search
                // banner and no-hits selectors.
                if tok.tag == "div" && tok.class_has("ido") && s.parent_is("body") {
                    ido_depth = depth;
                    ido_child = 0;
                    second_div = 0;
                } else if ido_depth > 0 && depth - 1 == ido_depth {
                    ido_child += 1;
                    if ido_child == 2 {
                        second_div = depth;
                    }
                }

                if tok.tag == "table" {
                    let v = if tok.class_has("gltc") {
                        Variant::Compact
                    } else if tok.class_has("gltm") {
                        Variant::Thumbnail
                    } else if tok.class_has("glte") {
                        Variant::Extended
                    } else if search && second_div > 0 && depth - 1 == second_div {
                        Variant::Plain
                    } else {
                        Variant::None
                    };
                    if v != Variant::None {
                        p.saw_result_table = true;
                    }
                    tables.push(TableFrame { depth, variant: v });
                }

                if tok.tag == "div" && tok.class_has("searchtext") {
                    p.search_text_found = true;
                    if second_div > 0 && depth - 1 == second_div {
                        search_depth = depth;
                    }
                }
                if tok.tag == "p" && second_div > 0 && depth - 1 == second_div {
                    no_hits_depth = depth;
                }

                if tok.tag == "a" {
                    finish_list_anchor(
                        &mut anchor,
                        &mut unext,
                        &mut dnext,
                        &mut rel_next,
                        &mut label_next,
                    );
                    anchor.active = true;
                    anchor.depth = depth;
                    anchor.href = tok.attr("href").unwrap_or_default();
                    anchor.id = tok.id();
                    anchor.rel = tok.attr("rel").unwrap_or_default();
                    anchor.text.clear();
                }

                if tok.tag == "tr" && !tables.is_empty() {
                    let top = *tables.last().expect("tables is non-empty");
                    if top.variant != Variant::None {
                        finish_row(&mut p, &mut row);
                        p.rows[top.variant as usize] += 1;
                        row = Some(ListRow::new(top.variant, top.depth, depth));
                    }
                }

                if let Some(r) = row.as_mut() {
                    let mut skip_cell_token = false;
                    if tok.tag == "td"
                        && !tables.is_empty()
                        && tables.last().expect("tables is non-empty").depth == r.table_depth
                    {
                        r.cell.clear();
                        r.cell_depth = depth;
                        r.direct_divs = 0;
                        r.first_div_depth = 0;
                        r.uploader_depth = 0;
                        r.div_caps.clear();
                        r.tag_caps.clear();
                        r.tag_titles.clear();
                        match r.variant {
                            Variant::Compact | Variant::Plain => {
                                if tok.class_has("gl1c") {
                                    r.cell = "cat".to_string();
                                } else if tok.class_has("gl2c") {
                                    r.cell = "media".to_string();
                                } else if tok.class_has("gl3c") {
                                    r.cell = "name".to_string();
                                    r.has_name = true;
                                } else if tok.class_has("gl4c") {
                                    r.cell = "uploader".to_string();
                                }
                            }
                            Variant::Thumbnail => {
                                if tok.class_has("gl1m") {
                                    r.cell = "cat".to_string();
                                } else if tok.class_has("gl2m") {
                                    r.cell = "media".to_string();
                                } else if tok.class_has("gl3m") {
                                    r.cell = "name".to_string();
                                    r.has_name = true;
                                } else if tok.class_has("gl5m") {
                                    r.cell = "uploader".to_string();
                                }
                            }
                            Variant::Extended => {
                                if tok.class_has("gl1e") {
                                    r.cell = "cover".to_string();
                                    r.has_cover = true;
                                } else if tok.class_has("gl2e") {
                                    r.cell = "info".to_string();
                                    r.has_info = true;
                                }
                            }
                            Variant::None => {}
                        }
                        if !r.cell.is_empty() {
                            skip_cell_token = true;
                        }
                    }

                    if !skip_cell_token {
                        match tok.tag.as_str() {
                            "div" => {
                                if r.cell == "media" || (r.cell == "info" && s.in_class("gl3e")) {
                                    r.div_caps.push(DivCapture {
                                        depth,
                                        order: r.div_order,
                                        b: String::new(),
                                    });
                                    r.div_order += 1;
                                }
                                if (r.cell == "name" && tok.class_has("gt"))
                                    || (r.cell == "info"
                                        && s.in_class("gl4e")
                                        && s.in_tag("tr")
                                        && !tables.is_empty()
                                        && tables.last().expect("non-empty").variant
                                            == Variant::None)
                                {
                                    let title = tok.attr("title").unwrap_or_default();
                                    r.tag_caps.push(DivCapture {
                                        depth,
                                        order: r.div_order,
                                        b: String::new(),
                                    });
                                    r.tag_titles.push(title);
                                    r.div_order += 1;
                                }
                                if r.cell == "uploader" && depth - 1 == r.cell_depth {
                                    r.direct_divs += 1;
                                    if r.direct_divs == 1 {
                                        r.first_div_depth = depth;
                                    }
                                }
                            }
                            "img" if r.cover.is_empty() => {
                                if r.cell == "media"
                                    && s.in_class("glthumb")
                                    && r.variant == Variant::Thumbnail
                                {
                                    r.cover = tok.attr_or("data-src", "");
                                    if r.cover.is_empty() {
                                        r.cover = tok.attr_or("src", "");
                                    }
                                } else if r.cell == "media" && s.in_class("glthumb") {
                                    r.cover = tok.attr_or("src", "");
                                } else if r.cell == "cover" {
                                    r.cover = tok.attr_or("data-src", "");
                                    if r.cover.is_empty() {
                                        r.cover = tok.attr_or("src", "");
                                    }
                                }
                            }
                            _ => {}
                        }

                        if tok.tag == "div"
                            && tok.class_has("ir")
                            && r.stars.is_empty()
                            && (r.cell == "media" || (r.cell == "info" && s.in_class("gl3e")))
                        {
                            r.stars = tok.attr("style").unwrap_or_default();
                        }

                        if tok.tag == "a" {
                            let href = tok.attr("href").unwrap_or_default();
                            match r.variant {
                                Variant::Compact | Variant::Plain | Variant::Thumbnail => {
                                    if r.cell == "name" && r.g_url.is_empty() {
                                        r.g_url = href;
                                    }
                                    if r.cell == "uploader"
                                        && !r.uploader_set
                                        && r.first_div_depth > 0
                                        && depth - 1 == r.first_div_depth
                                    {
                                        r.uploader_set = true;
                                        r.uploader_depth = depth;
                                    }
                                }
                                Variant::Extended => {
                                    if r.cell == "info"
                                        && s.in_class("gl2e")
                                        && r.g_url.is_empty()
                                        && href.contains("/g/")
                                    {
                                        r.g_url = href.clone();
                                    }
                                    if r.cell == "info"
                                        && s.in_class("gl3e")
                                        && s.parent_is("div")
                                        && !r.uploader_set
                                        && href.contains("/uploader/")
                                    {
                                        r.uploader_set = true;
                                        r.uploader_depth = depth;
                                    }
                                }
                                Variant::None => {}
                            }
                        }
                    }
                }
            }
            TokenType::Text => {
                let depth = s.depth() as i64;
                if s.in_tag("script") {
                    script.push_str(&tok.text);
                }
                if search_depth != 0 && depth >= search_depth && s.in_class("searchtext") {
                    search_text.push_str(&tok.text);
                }
                if no_hits_depth != 0 && depth >= no_hits_depth {
                    no_hits_text.push_str(&tok.text);
                }
                if anchor.active {
                    anchor.text.push_str(&tok.text);
                }
                if let Some(r) = row.as_mut() {
                    for cap in &mut r.div_caps {
                        cap.b.push_str(&tok.text);
                    }
                    for cap in &mut r.tag_caps {
                        cap.b.push_str(&tok.text);
                    }
                    match r.variant {
                        Variant::Compact | Variant::Plain => match r.cell.as_str() {
                            "cat" => {
                                if s.in_class("cn") {
                                    r.cat.push_str(&tok.text);
                                }
                            }
                            "name" => {
                                if s.in_class("glink") {
                                    r.title.push_str(&tok.text);
                                }
                            }
                            "uploader" if r.uploader_depth != 0 && s.in_tag("a") => {
                                r.uploader.push_str(&tok.text);
                            }
                            _ => {}
                        },
                        Variant::Thumbnail => match r.cell.as_str() {
                            "cat" => {
                                if s.in_class("cs") {
                                    r.cat.push_str(&tok.text);
                                }
                            }
                            "name" => {
                                if s.in_class("glink") {
                                    r.title.push_str(&tok.text);
                                }
                            }
                            "uploader" if r.uploader_depth != 0 && s.in_tag("a") => {
                                r.uploader.push_str(&tok.text);
                            }
                            _ => {}
                        },
                        Variant::Extended => {
                            if r.cell == "info" {
                                if s.in_class("gl3e") && s.in_class("cn") {
                                    r.cat.push_str(&tok.text);
                                }
                                if s.in_class("gl4e") && s.in_class("glink") {
                                    r.title.push_str(&tok.text);
                                }
                                if r.uploader_depth != 0 && s.in_tag("a") {
                                    r.uploader.push_str(&tok.text);
                                }
                            }
                        }
                        Variant::None => {}
                    }
                }
            }
            TokenType::EndTag => {
                let closing_depth = s.depth() as i64 + 1;
                if tok.tag == "a" && anchor.active && closing_depth == anchor.depth {
                    finish_list_anchor(
                        &mut anchor,
                        &mut unext,
                        &mut dnext,
                        &mut rel_next,
                        &mut label_next,
                    );
                }
                if tok.tag == "p" && no_hits_depth != 0 && closing_depth == no_hits_depth {
                    no_hits_depth = 0;
                }
                if tok.tag == "div" && search_depth != 0 && closing_depth == search_depth {
                    search_depth = 0;
                }
                if row.is_some() {
                    close_div_caps(&mut row, s.depth() as i64);
                    let mut end_row = false;
                    if let Some(r) = row.as_mut() {
                        if tok.tag == "a"
                            && r.uploader_depth != 0
                            && closing_depth == r.uploader_depth
                        {
                            r.uploader_depth = 0;
                        }
                        if tok.tag == "td" && r.cell_depth != 0 && closing_depth == r.cell_depth {
                            r.cell.clear();
                            r.cell_depth = 0;
                            r.uploader_depth = 0;
                        }
                        end_row = tok.tag == "tr"
                            && !tables.is_empty()
                            && tables.last().expect("non-empty").depth == r.table_depth
                            && closing_depth == r.depth;
                    }
                    if end_row {
                        finish_row(&mut p, &mut row);
                    }
                }
                if tok.tag == "div" && ido_depth > 0 && closing_depth == ido_depth {
                    ido_depth = 0;
                    second_div = 0;
                }
                if tok.tag == "table" {
                    while tables
                        .last()
                        .is_some_and(|frame| frame.depth > s.depth() as i64)
                    {
                        if let Some(frame) = tables.pop() {
                            if frame.variant != Variant::None {
                                main_table_closed = true;
                            }
                        }
                    }
                    let pop_row = row
                        .as_ref()
                        .is_some_and(|r| r.table_depth > s.depth() as i64);
                    if pop_row {
                        finish_row(&mut p, &mut row);
                    }
                }
                if tok.tag == "script"
                    && main_table_closed
                    && row.is_none()
                    && !anchor.active
                    && has_listing_nav_script(&script)
                {
                    break;
                }
                if tok.tag == "body" || tok.tag == "html" {
                    break;
                }
            }
        }
    }
    finish_list_anchor(
        &mut anchor,
        &mut unext,
        &mut dnext,
        &mut rel_next,
        &mut label_next,
    );
    finish_row(&mut p, &mut row);
    p.err = s.err().map(|err| Error::parse_wrap("list page", err));

    p.next_url = unext;
    if p.next_url.is_empty() {
        p.next_url = dnext;
    }
    if p.next_url.is_empty() {
        p.next_url = rel_next;
    }
    if p.next_url.is_empty() {
        p.next_url = label_next;
    }

    p.nav = parse_listing_nav_bytes(script.as_bytes());
    let (total, ok) = parse_search_total_text(&search_text);
    p.search_total = total;
    p.search_total_ok = ok;
    p.no_hits = no_hits_text;
    p
}

/// Tokenizes one listing or search page and returns the selected result
/// table, navigation metadata, next-page cursor, search banner fields and
/// no-hits message from a single pass.
pub fn parse_list_page(data: &[u8], search: bool) -> ListPage {
    parse_list_page_with_error(data, search).unwrap_or_default()
}

/// [`parse_list_page`] with explicit error reporting for empty input and
/// tokenizer failures. A valid page without a result table is still returned
/// with `results_found == false` and no error.
pub fn parse_list_page_with_error(data: &[u8], search: bool) -> Result<ListPage, Error> {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(Error::parse_kind("list page", ErrorKind::EmptyInput, ""));
    }
    let p = scan_list_page(data, search);
    if let Some(err) = p.err.clone() {
        return Err(err);
    }
    let selected = p.selected();
    let (results, results_found) = match selected {
        Some(results) => (results, true),
        None => (Vec::new(), false),
    };
    Ok(ListPage {
        results,
        results_found,
        nav: p.nav,
        next_url: p.next_url,
        search_total: p.search_total,
        search_total_ok: p.search_total_ok,
        no_hits: p.no_hits,
    })
}

fn has_listing_nav_script(script: &str) -> bool {
    script.contains("var nexturl=")
        || script.contains("var prevurl=")
        || script.contains("var mindate=")
        || script.contains("var maxdate=")
        || script.contains("var rangemin=")
        || script.contains("var rangemax=")
        || script.contains("var rangespan=")
}

fn no_results_error(op: &str, detail: &str) -> Error {
    Error::with_kinds(
        vec![ErrorKind::Parse, ErrorKind::NoResultsTable],
        format!(
            "ehentai: {} parse: ehentai: no results table found: {}",
            op, detail
        ),
    )
}

/// Parses a gallery listing page and returns its results.
pub fn parse_gallery_list(data: &[u8]) -> Result<Vec<SearchResult>, Error> {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(Error::parse_kind("gallery list", ErrorKind::EmptyInput, ""));
    }
    let p = scan_list_page(data, false);
    if let Some(err) = p.err.clone() {
        return Err(err);
    }
    p.selected()
        .ok_or_else(|| no_results_error("gallery list", "empty gallery list"))
}

/// Parses a search result page and returns its results.
pub fn parse_search_results(data: &[u8]) -> Result<Vec<SearchResult>, Error> {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(Error::parse_kind(
            "search results",
            ErrorKind::EmptyInput,
            "",
        ));
    }
    let p = scan_list_page(data, true);
    if let Some(err) = p.err.clone() {
        return Err(err);
    }
    p.selected()
        .ok_or_else(|| no_results_error("search results", "empty results table"))
}

/// Extracts the result total from a search page. The boolean is false when no
/// recognized total banner is present or tokenization failed.
pub fn parse_search_total(data: &[u8]) -> (i64, bool) {
    let p = scan_list_page(data, true);
    if p.err.is_some() {
        return (0, false);
    }
    (p.search_total, p.search_total_ok)
}

/// Extracts the result total from search banner text.
pub fn parse_search_total_text(text: &str) -> (i64, bool) {
    if let Some(caps) = FOUND_RE.captures(text) {
        if let Some(m) = caps.get(1) {
            let total_str = m.as_str().replace(',', "");
            return match parse_i64_exact(&total_str) {
                Some(total) => (total, true),
                None => (0, false),
            };
        }
        return (0, false);
    }
    if FOUND_THOUSANDS_RE.is_match(text) {
        return (9999, true);
    }
    (0, false)
}

/// Scans a listing page and returns its navigation metadata.
pub fn parse_listing_nav(data: &[u8]) -> ListingNav {
    scan_list_page(data, false).nav
}

/// [`parse_listing_nav`] for a string script/document.
pub fn parse_listing_nav_text(text: &str) -> ListingNav {
    parse_listing_nav_bytes(text.as_bytes())
}

/// Reads the site's seven navigation assignments directly from the script
/// buffer.
pub fn parse_listing_nav_bytes(data: &[u8]) -> ListingNav {
    let prev = listing_nav_string(data, b"var prevurl=\"")
        .map(|raw| cursor_from_url(&raw))
        .unwrap_or_default();
    let next = listing_nav_string(data, b"var nexturl=\"")
        .map(|raw| cursor_from_url(&raw))
        .unwrap_or_default();
    let min_date = listing_nav_string(data, b"var mindate=\"").unwrap_or_default();
    let max_date = listing_nav_string(data, b"var maxdate=\"").unwrap_or_default();
    let range_min = listing_nav_int(data, b"var rangemin=");
    let range_max = listing_nav_int(data, b"var rangemax=");
    let range_span = listing_nav_int(data, b"var rangespan=");
    ListingNav {
        prev,
        next,
        min_date,
        max_date,
        range_min,
        range_max,
        range_span,
    }
}

fn cursor_from_url(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let Some(qpos) = raw.find('?') else {
        return String::new();
    };
    let after = &raw[qpos + 1..];
    let query = after.split('#').next().unwrap_or("");
    let mut next: Option<String> = None;
    let mut prev: Option<String> = None;
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        if k.as_ref() == "next" && next.is_none() {
            next = Some(v.into_owned());
        } else if k.as_ref() == "prev" && prev.is_none() {
            prev = Some(v.into_owned());
        }
    }
    if let Some(v) = next {
        if !v.is_empty() {
            return v;
        }
    }
    prev.unwrap_or_default()
}

fn find_subslice(data: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > data.len() {
        return None;
    }
    data.windows(needle.len())
        .position(|window| window == needle)
}

fn listing_nav_string(data: &[u8], assignment: &[u8]) -> Option<String> {
    let start = find_subslice(data, assignment)?;
    let after = &data[start + assignment.len()..];
    let end = after.iter().position(|&b| b == b'"')?;
    Some(String::from_utf8_lossy(&after[..end]).into_owned())
}

fn listing_nav_int(data: &[u8], assignment: &[u8]) -> i64 {
    let Some(start) = find_subslice(data, assignment) else {
        return 0;
    };
    let after = &data[start + assignment.len()..];
    let end = after
        .iter()
        .position(|&b| !b.is_ascii_digit())
        .unwrap_or(after.len());
    if end == 0 {
        return 0;
    }
    parse_i64_exact(&String::from_utf8_lossy(&after[..end])).unwrap_or(0)
}

/// Returns the next-page URL from a listing or search document, or an empty
/// string when the page has no next link.
pub fn extract_next_url(data: &[u8]) -> String {
    scan_list_page(data, false).next_url
}
