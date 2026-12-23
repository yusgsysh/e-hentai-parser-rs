//! An E-Hentai / ExHentai SDK and the streaming HTML parsers it is built on.
//!
//! The crate has two layers:
//!
//! - **Parser layer** — stateless functions over raw HTML bytes. Bring your
//!   own HTML and get typed Rust values back. Parsing is incremental: an
//!   `html5ever` tokenizer is driven in bounded chunks through a small
//!   open-element stack (no DOM tree), and each parser returns as soon as the
//!   data it needs has been matched.
//! - **Client layer** — [`Client`] wraps a blocking HTTP client with cookie
//!   handling, rate limiting, bounded retries, timeouts, same-origin
//!   redirects, response-size limits, typed errors, authentication checks and
//!   automatic parser dispatch.
//!
//! The crate never reads environment variables itself; callers load secrets
//! into [`Config::cookie`] from their own configuration or environment.

#![forbid(unsafe_code)]

pub mod auth;
pub mod client;
pub mod errors;
pub mod htmlscan;
pub mod types;

mod gallery_details_parse;
mod gallery_parse;
mod image_parse;
mod listpage;
mod mytags_parse;
mod parse;
mod search;
mod torrents_parse;

pub use auth::{AuthState, AuthStatus};
pub use client::{
    new_client, sanitize_url, Client, Config, CookieJar, RedirectCallback,
    DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_MAX_RETRIES, DEFAULT_REQUEST_INTERVAL, DEFAULT_RETRY_DELAY,
    DEFAULT_TIMEOUT, DEFAULT_USER_AGENT,
};
pub use errors::{Error, ErrorKind, Result};
pub use gallery_details_parse::{parse_gallery_detail, parse_gallery_detail_with_error};
pub use gallery_parse::{
    extract_gallery_pages, gallery_total_images, page_url_gallery_id, parse_gallery_document,
    parse_gallery_document_with_error,
};
pub use image_parse::{build_nl_fallback_url, parse_page_image, parse_page_image_with_error};
pub use listpage::{
    extract_next_url, parse_gallery_list, parse_list_page, parse_list_page_with_error,
    parse_listing_nav, parse_listing_nav_bytes, parse_listing_nav_text, parse_search_results,
    parse_search_total, parse_search_total_text,
};
pub use mytags_parse::parse_my_tags;
pub use parse::{build_category_filter, parse_gallery_url, parse_stars};
pub use search::build_search_query;
pub use torrents_parse::{
    parse_gallery_torrent_info, parse_gallery_torrent_info_with_error, parse_gallery_torrents,
    parse_gallery_torrents_with_error,
};
pub use types::{
    encode_pairs, DetailClass, GalleryDetail, GalleryListing, GalleryPageThumb, GalleryPages,
    GalleryTorrent, GalleryTorrentInfo, Image, ListPage, ListingNav, ListingNavOptions,
    ListingOptions, MyTags, MyTagsSnapshot, Pagination, Query, SearchOptions, SearchResult, Site,
    TagItem, Torrent, TorrentInfo, UserTag,
};
