//! Data models returned by the parser and client layers.

use std::fmt;

use serde::Serialize;

/// Identifies the upstream host a client talks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize)]
pub enum Site {
    /// The public E-Hentai site (`https://e-hentai.org`).
    #[default]
    #[serde(rename = "e-hentai")]
    EHentai,
    /// The ExHentai site (`https://exhentai.org`).
    #[serde(rename = "exhentai")]
    ExHentai,
}

impl Site {
    /// Returns the canonical string name of the site.
    pub fn as_str(self) -> &'static str {
        match self {
            Site::EHentai => "e-hentai",
            Site::ExHentai => "exhentai",
        }
    }

    /// Returns the canonical origin URL for the site.
    pub fn base_url(self) -> &'static str {
        match self {
            Site::EHentai => "https://e-hentai.org",
            Site::ExHentai => "https://exhentai.org",
        }
    }

    /// Parses a site name or alias case-insensitively. An empty string
    /// defaults to E-Hentai.
    pub fn parse(raw: &str) -> crate::errors::Result<Self> {
        let key = raw.trim().to_ascii_lowercase();
        match key.as_str() {
            "" | "e-hentai" | "ehentai" | "e-hentai.org" | "eh" => Ok(Site::EHentai),
            "exhentai" | "ex-hentai" | "exhentai.org" | "ex" => Ok(Site::ExHentai),
            _ => Err(crate::errors::Error::invalid_config(format!(
                "unknown site {:?} (want {:?} or {:?})",
                raw,
                Site::EHentai.as_str(),
                Site::ExHentai.as_str()
            ))),
        }
    }
}

impl fmt::Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One query parameter value builder. Mirrors `url.Values` for the small set
/// of parameters this crate constructs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pairs: Vec<(String, String)>,
}

impl Query {
    /// Creates an empty query.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets `key` to `value`, replacing an existing value for the key.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        if let Some(pair) = self.pairs.iter_mut().find(|(k, _)| *k == key) {
            pair.1 = value;
        } else {
            self.pairs.push((key, value));
        }
    }

    /// Returns the first value for `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Returns whether the query has no parameters.
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// Returns the number of parameters.
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// Iterates over key/value pairs in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> + '_ {
        self.pairs.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Returns the raw key/value pairs.
    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    /// Consumes the query and returns the raw key/value pairs.
    pub fn into_pairs(self) -> Vec<(String, String)> {
        self.pairs
    }

    /// Encodes the parameters as `application/x-www-form-urlencoded`.
    pub fn encode(&self) -> String {
        encode_pairs(&self.pairs)
    }
}

/// Encodes key/value pairs as `application/x-www-form-urlencoded`.
pub fn encode_pairs(pairs: &[(String, String)]) -> String {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(k, v);
    }
    ser.finish()
}

/// Represents a parsed search or gallery listing result.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SearchResult {
    pub domain: String,
    pub gallery_id: i64,
    pub token: String,
    pub cat: String,
    pub cover: String,
    pub posted: String,
    pub rating: f64,
    pub url: String,
    pub title: String,
    pub tags: Vec<String>,
    pub uploader: String,
    pub pages: i64,
}

/// A tag parsed from a gallery detail page's tag table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TagItem {
    pub namespace: String,
    pub name: String,
}

/// Represents parsed gallery detail page data.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct GalleryDetail {
    pub domain: String,
    pub gallery_id: i64,
    pub token: String,
    pub cover: String,
    pub title: String,
    pub title_jpn: String,
    pub cat: String,
    pub uploader: String,
    pub posted: String,
    pub parent: i64,
    pub visible: String,
    pub language: String,
    pub translated: String,
    pub file_size: String,
    pub length: i64,
    pub favorited: i64,
    pub rating_count: i64,
    pub rating: f64,
    pub torrent_count: i64,
    pub tags: Vec<TagItem>,
}

/// Describes where a page thumbnail lives inside the gallery's sprite image.
/// The site renders thumbnails with a CSS background-position, so the visible
/// cell is `(x, y)` with size `(width, height)` in sprite pixels.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GalleryPageThumb {
    pub sprite_url: String,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

/// Carries the upstream "Jump/Seek" query parameters.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ListingNavOptions {
    /// A date expression (`YYYY`, `YY-MM` or `YYYY-MM-DD`).
    pub seek: String,
    /// A relative offset (for example `3d`, `1w`, `6m`, `1y`).
    pub jump: String,
}

impl ListingNavOptions {
    /// Merges the navigation parameters into an existing query.
    pub fn apply(&self, q: &mut Query) {
        if !self.seek.is_empty() {
            q.set("seek", &self.seek);
        }
        if !self.jump.is_empty() {
            q.set("jump", &self.jump);
        }
    }
}

/// Navigation metadata parsed from a listing page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ListingNav {
    pub prev: String,
    pub next: String,
    pub min_date: String,
    pub max_date: String,
    pub range_min: i64,
    pub range_max: i64,
    pub range_span: i64,
}

/// Controls the search parameters encoded by [`build_search_query`] and used
/// by [`crate::Client::search`].
///
/// [`build_search_query`]: crate::build_search_query
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchOptions {
    /// The free-form `f_search` value.
    pub keyword: String,
    /// Restricts results to the named categories. Empty means all.
    pub categories: Vec<String>,
    /// Tags appended to the search term as `tag:<tag>`.
    pub tags: Vec<String>,
    pub min_pages: Option<i64>,
    pub max_pages: Option<i64>,
    pub min_rating: Option<i64>,
    pub has_torrent: bool,
    pub include_expunged: bool,
    pub disable_language_filter: bool,
    pub disable_uploader_filter: bool,
    pub disable_tag_filter: bool,
}

/// One tag row on the source My Tags page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct UserTag {
    pub tag_id: i64,
    /// The full `namespace:name` form from the preview title attribute.
    pub tag: String,
    pub watch: bool,
    pub hide: bool,
    /// Empty means the default colour for the tag's state.
    pub color: String,
    pub weight: i64,
}

/// A parsed `/mytags` page: the account API credentials, the active tagset and
/// every row currently configured on the source.
///
/// `api_uid` and `api_key` are authentication material. They are excluded from
/// JSON serialization and redacted by `Debug`/`Display` so accidental logging
/// does not leak credentials. Code that only needs the public tag
/// configuration should use [`MyTagsSnapshot::public`].
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
pub struct MyTagsSnapshot {
    #[serde(skip_serializing)]
    pub api_uid: i64,
    #[serde(skip_serializing)]
    pub api_key: String,
    pub tagset_id: i64,
    pub tagset_color: String,
    pub tags: Vec<UserTag>,
}

impl MyTagsSnapshot {
    /// Returns a copy of the non-sensitive My Tags data.
    pub fn public(&self) -> MyTags {
        MyTags {
            tagset_id: self.tagset_id,
            tagset_color: self.tagset_color.clone(),
            tags: self.tags.clone(),
        }
    }
}

impl fmt::Debug for MyTagsSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MyTagsSnapshot")
            .field("tagset_id", &self.tagset_id)
            .field("tagset_color", &self.tagset_color)
            .field("tags", &self.tags.len())
            .finish()
    }
}

impl fmt::Display for MyTagsSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "MyTagsSnapshot{{TagsetID:{} TagsetColor:{:?} Tags:{}}}",
            self.tagset_id,
            self.tagset_color,
            self.tags.len()
        )
    }
}

/// The public, non-sensitive part of a [`MyTagsSnapshot`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MyTags {
    pub tagset_id: i64,
    pub tagset_color: String,
    pub tags: Vec<UserTag>,
}

/// One torrent entry from the ExHentai gallery torrents page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GalleryTorrent {
    pub gtid: String,
    pub name: String,
    pub size: String,
    pub posted: String,
    pub seeds: i64,
    pub peers: i64,
    pub downloads: i64,
    pub uploader: String,
    /// The upstream redistributable `.torrent` link. It is not exposed in
    /// serialized API output.
    #[serde(skip_serializing)]
    pub download_url: String,
}

/// The expanded "Information" view of one torrent: tracker stats, the
/// personal/redistributable download links and the uploader comment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GalleryTorrentInfo {
    pub posted: String,
    pub seeds: i64,
    pub uploader: String,
    pub dlers: i64,
    pub size: String,
    pub completes: i64,
    pub comments: String,
    pub personalized: bool,
}

/// The expanded "Information" view plus the raw personal and redistributable
/// download links parsed from the response page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TorrentInfo {
    pub info: GalleryTorrentInfo,
    pub personalized_url: String,
    pub redistributable_url: String,
}

/// Classifies a gallery detail document while it is parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetailClass {
    /// A regular gallery detail page.
    #[default]
    Ok,
    /// The empty ExHentai rejection page.
    SadPanda,
    /// The temporary IP-ban marker was present.
    IPBanned,
    /// The tokenizer failed before the page was fully read.
    ParseError,
}

/// The result of one streaming pass over a listing or search page.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ListPage {
    pub results: Vec<SearchResult>,
    pub results_found: bool,
    pub nav: ListingNav,
    pub next_url: String,
    pub search_total: i64,
    pub search_total_ok: bool,
    pub no_hits: String,
}

impl ListPage {
    /// Returns the pagination view of this parsed list page.
    pub fn pagination(&self) -> Pagination {
        Pagination {
            next_url: self.next_url.clone(),
            prev: self.nav.prev.clone(),
            next: self.nav.next.clone(),
        }
    }
}

/// The structured result of a gallery page-list document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GalleryPages {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub gallery_url: String,
    pub total: i64,
    pub page_urls: Vec<String>,
    pub thumbnails: Vec<GalleryPageThumb>,
}

/// The structured result of an image page document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Image {
    pub page_url: String,
    pub image_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub onclick: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub nl_fallback_url: String,
}

/// Controls the URL built by [`crate::Client::get_gallery_listing`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListingOptions {
    /// Optionally restricts the listing to named categories.
    pub categories: Vec<String>,
    /// Carries the Jump/Seek query parameters.
    pub nav: ListingNavOptions,
}

/// A small view of the cursor/next links parsed from a listing or search page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Pagination {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub next_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub prev: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub next: String,
}

/// Alias for [`ListPage`] kept for callers that prefer the model name.
pub type GalleryListing = ListPage;

/// Alias for [`GalleryTorrent`].
pub type Torrent = GalleryTorrent;
