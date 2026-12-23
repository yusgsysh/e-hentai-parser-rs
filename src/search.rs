//! Upstream search query construction.

use crate::parse::build_category_filter;
use crate::types::{Query, SearchOptions};

/// Renders the upstream search query parameters for a keyword, category
/// filter and optional advanced filters.
pub fn build_search_query<S: AsRef<str>>(
    keyword: &str,
    categories: &[S],
    opts: Option<&SearchOptions>,
) -> Query {
    let mut q = Query::new();

    if !categories.is_empty() {
        let cat_val = build_category_filter(categories);
        if !cat_val.is_empty() {
            q.set("f_cats", cat_val);
        }
    }

    let Some(opts) = opts else {
        if !keyword.is_empty() {
            q.set("f_search", keyword);
        }
        return q;
    };

    let mut advanced = false;

    let mut search_terms: Vec<String> = Vec::with_capacity(opts.tags.len() + 1);
    if !keyword.is_empty() {
        search_terms.push(keyword.to_string());
    }
    for tag in &opts.tags {
        let tag = tag.trim();
        if !tag.is_empty() {
            search_terms.push(format!("tag:{}", tag));
        }
    }
    if !search_terms.is_empty() {
        q.set("f_search", search_terms.join(" "));
    }
    if !opts.tags.is_empty() {
        advanced = true;
    }

    // ExHentai treats empty/zero page bounds as "unset", so only forward
    // positive values.
    if let Some(min_pages) = opts.min_pages {
        if min_pages > 0 {
            q.set("f_spf", min_pages.to_string());
            advanced = true;
        }
    }
    if let Some(max_pages) = opts.max_pages {
        if max_pages > 0 {
            q.set("f_spt", max_pages.to_string());
            advanced = true;
        }
    }
    if let Some(min_rating) = opts.min_rating {
        q.set("f_srdd", min_rating.to_string());
        advanced = true;
    }
    if opts.has_torrent {
        q.set("f_sto", "on");
        advanced = true;
    }
    if opts.include_expunged {
        q.set("f_sh", "on");
        advanced = true;
    }
    if opts.disable_language_filter {
        q.set("f_sfl", "on");
        advanced = true;
    }
    if opts.disable_uploader_filter {
        q.set("f_sfu", "on");
        advanced = true;
    }
    if opts.disable_tag_filter {
        q.set("f_sft", "on");
        advanced = true;
    }

    if advanced {
        q.set("advsearch", "1");
    }

    q
}
