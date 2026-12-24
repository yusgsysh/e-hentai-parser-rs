# e-hentai-parser (Rust)

A Rust port of the Go
[`e-hentai-parser`](https://github.com/yusgsysh/e-hentai-parser) SDK: a
streaming HTML parser and a blocking HTTP client for E-Hentai
(`e-hentai.org`) and ExHentai (`exhentai.org`).

The crate has two layers, mirroring the original project:

- **Parser layer** — stateless functions over raw HTML bytes. Bring your own
  HTML and get typed Rust values back. Parsing is single-pass and streaming:
  tokens come from `html5ever`'s spec-compliant tokenizer and are consumed
  through a small open-element stack, without building a DOM tree. Input is
  fed in bounded 4 KiB UTF-8 chunks, and each parser returns as soon as the
  structures it needs have been matched instead of tokenizing the whole page.
- **Client layer** — [`Client`] wraps a blocking HTTP client with cookie
  handling, rate limiting, bounded retries, timeouts, same-origin redirect
  enforcement, response-size limits, typed errors, authentication checks and
  automatic parser dispatch.

The crate never reads environment variables itself; callers load secrets into
`Config::cookie` from their own configuration or environment.

## Install

```toml
[dependencies]
e-hentai-parser = { git = "https://github.com/yusgsysh/e-hentai-parser-rs", tag = "v0.1.0" }
```

Pin a release tag (`v0.1.0` corresponds to the `0.1.0` crate version) for
reproducible dependency resolution.

Requires Rust 1.85 or newer (the `html5ever` 0.40 MSRV). The crate is built
and accepted by GitHub Actions on every push to `main` (see
`.github/workflows/ci.yml`): formatting check, Clippy with warnings as
errors, all unit/integration/doc tests, and a release build.

## SDK quick start

```rust
use e_hentai_parser::{Config, ErrorKind, Site, new_client};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut cfg = Config::default();
    cfg.site = Site::ExHentai;
    cfg.cookie = "ipb_member_id=...; ipb_pass_hash=...; igneous=...".into();
    cfg.timeout = std::time::Duration::from_secs(30);
    cfg.max_retries = 2;
    cfg.request_interval = std::time::Duration::from_secs(2);

    let client = new_client(cfg)?;
    match client.get_gallery("https://exhentai.org/g/123456/abcdef1234/") {
        Ok(detail) => println!("{} ({} pages, {:.1})", detail.title, detail.length, detail.rating),
        Err(err) if err.is(ErrorKind::NotAuthenticated) => println!("session rejected"),
        Err(err) if err.is(ErrorKind::SessionExpired) => println!("ExHentai session expired (sad panda)"),
        Err(err) if err.is(ErrorKind::IpBanned) => println!("temporary IP ban"),
        Err(err) if err.is(ErrorKind::RateLimited) => println!("rate limited"),
        Err(err) => println!("request failed: {err}"),
    }
    Ok(())
}
```

`Config::default()` talks to E-Hentai with a 30s per-attempt timeout, two
retries, a 1s minimum request interval and a 10 MiB response cap. Set
`timeout` or `request_interval` to `Duration::ZERO` to disable those features.
Negative `max_retries` disables retries.

### Cookies and authentication

The client always sends `sl=dm_2`, pinning listing pages to the Extended
layout this SDK parses. Caller-supplied values for `sl` are overridden.

Pass a raw `Cookie` header value in `Config::cookie`, or provide an external
`CookieJar` via `Config::cookie_jar`:

```rust
use e_hentai_parser::{Config, CookieJar, Site, new_client};

let jar = CookieJar::new();
jar.set("ipb_member_id", "12345");

let cfg = Config {
    site: Site::ExHentai,
    cookie_jar: Some(jar),
    ..Config::default()
};
let client = new_client(cfg)?;
```

Cookies are validated (no CR/LF/NUL, bounded size, at least one `name=value`
pair) and sent only to the configured origin.

Authentication status is based on the real `/mytags` response, never on the
presence of a cookie:

```rust
let status = client.check_auth()?;
println!("{} {:?} {:?}", status.authenticated, status.state, status.reason);
```

`AuthState` distinguishes `Authenticated`, `NotLoggedIn`, `SessionExpired`,
`PermissionDenied`, `IpBanned`, `RateLimited`, `AccessBlocked` and `Unknown`.
`get_my_tags()` returns a `MyTagsSnapshot`; its `api_uid`/`api_key` fields are
skipped by serde and redacted by `Debug`/`Display`. Use `snapshot.public()`
when only non-sensitive tag data is needed.

### Client methods

All network operations are blocking, concurrency-safe and return
`Result<T, Error>`:

- `get_gallery(url)` / `get_gallery_by_id(id, token)` → `GalleryDetail`
- `get_gallery_pages(url)` → `GalleryPages` (page URLs, sprite thumbnail
  geometry, total image count)
- `get_image(url)` → `Image` (full image URL, `nl()` handler, fallback URL)
- `get_torrents(url)` → `Vec<GalleryTorrent>` (derives `gid` and `t` from the
  gallery URL)
- `get_torrent_info(url, gtid)` → `TorrentInfo` (POSTs
  `gtid=<id>&torrent_info=Information` to `gallerytorrents.php`)
- `get_my_tags()` → `MyTagsSnapshot`
- `search(options)` / `get_search_page(page_url)` → `ListPage`
- `get_gallery_listing(options)` / `get_listing_page(page_url)` → `ListPage`
- `check_auth()` / `is_authenticated()` → authentication status

### Error handling

Errors carry one or more [`ErrorKind`] categories and an optional HTTP status
code. This mirrors Go's `errors.Is`/`errors.As`:

```rust
use e_hentai_parser::ErrorKind;

if let Err(err) = client.get_gallery(url) {
    if err.is(ErrorKind::NotAuthenticated) { /* ... */ }
    if err.is(ErrorKind::HttpStatus) {
        eprintln!("status={:?} url={}", err.status_code(), err);
    }
    if err.is(ErrorKind::Parse) { /* tokenizer or structural parse failure */ }
}
```

Kinds include `EmptyInput`, `InvalidArgument`, `InvalidUrl`, `InvalidConfig`,
`Parse`, `UnexpectedPage`, `NotAuthenticated`, `SessionExpired`,
`PermissionDenied`, `IpBanned`, `RateLimited`, `AccessBlocked`,
`GalleryUnavailable`, `HttpStatus`, `ResponseTooLarge`, `TooManyRedirects`,
`CrossOriginRedirect`, `NoResultsTable`, `MissingCredentials`, `Timeout`,
`Cancelled` and `Network`. URLs in errors and logs are sanitized
(`sanitize_url`): userinfo, fragments and sensitive query values are removed.

### HTTP behaviour

- Blocking `reqwest` client with rustls TLS; optional HTTP/HTTPS/SOCKS proxy.
- Per-attempt timeout (including response body reading), 1s default minimum
  request spacing, bounded retries (default 2, max 10) with exponential
  backoff, `Retry-After` support (seconds or HTTP date) and a 60s retry-wait
  safety cap.
- Retries only on network/timeout-free transport errors and
  408/429/500/502/503/504 responses; per-attempt timeouts are not retried.
- Redirects: at most 5 hops, same scheme/host/port only, no userinfo;
  cross-origin redirects fail with `CrossOriginRedirect`. An optional
  `Config::check_redirect` callback runs after the built-in checks.
- Only HTTP 200 is accepted; response bodies are capped by
  `Config::max_response_bytes` and excess bodies fail with `ResponseTooLarge`.

## Standalone parser usage

The parser layer works without the client:

```rust
use e_hentai_parser::*;

fn parse_gallery(gallery_url: &str, html: &[u8]) {
    match parse_gallery_detail_with_error(gallery_url, html) {
        Err(err) => println!("parse error: {err}"),
        Ok((detail, class)) => match class {
            DetailClass::SadPanda => println!("ExHentai rejected the session"),
            DetailClass::IPBanned => println!("temporary IP ban"),
            DetailClass::Ok => println!("{}", detail.title),
            DetailClass::ParseError => println!("tokenizer failed"),
        },
    }

    // Build a listing/search query without making a request.
    let q = build_search_query("artist", &["doujinshi"], None);
    println!("{}", q.encode());
}
```

Public parser API:

- Gallery detail: `parse_gallery_detail`,
  `parse_gallery_detail_with_error`.
- Gallery pages: `parse_gallery_document`,
  `parse_gallery_document_with_error`, `extract_gallery_pages`,
  `gallery_total_images`, `page_url_gallery_id`.
- Listings/search: `parse_list_page`, `parse_list_page_with_error`,
  `parse_gallery_list`, `parse_search_results`, `parse_search_total`,
  `parse_search_total_text`, `parse_listing_nav`,
  `parse_listing_nav_text`, `parse_listing_nav_bytes`, `extract_next_url`,
  `build_search_query`, `build_category_filter`.
- Image pages: `parse_page_image`, `parse_page_image_with_error`,
  `build_nl_fallback_url`.
- Torrents: `parse_gallery_torrents`,
  `parse_gallery_torrents_with_error`, `parse_gallery_torrent_info`,
  `parse_gallery_torrent_info_with_error`.
- My Tags: `parse_my_tags` (returns `MissingCredentials` when the page lacks
  `apiuid`/`apikey`; snapshots redact credentials in JSON and formatting).
- URL/rating helpers: `parse_gallery_url`, `parse_stars`.

Malformed or truncated HTML never panics; tokenizer failures are reported by
the `*_with_error` functions and typed error kinds.

### Streaming and early return

`Scanner` wraps `html5ever::tokenizer::Tokenizer` directly (no `TreeBuilder`
and no DOM). The tokenizer sink pushes emitted tokens into a small queue and
`Scanner` pulls them one at a time while keeping its own open-element stack.
Parsers stop at the earliest point where their result is complete — for
example once the tag list and metadata rows are closed on a gallery page,
once the result table and navigation script are complete on a listing page,
or once the `#torrentinfo` container closes on a torrents page. Unread input
is never tokenized.

## Project layout

```
src/
  lib.rs                   crate exports
  errors.rs                Error / ErrorKind / Result
  types.rs                 models and query helpers
  htmlscan.rs              html5ever streaming tokenizer adapter + open-element stack
  parse.rs                 rating, gallery URL, category filter helpers
  gallery_details_parse.rs gallery detail parser
  gallery_parse.rs         gallery page-list parser
  listpage.rs              listing/search parser and navigation
  image_parse.rs           image page parser and nl fallback URL
  mytags_parse.rs          My Tags parser
  torrents_parse.rs        torrents and torrent-info parser
  search.rs                search query builder
  auth.rs                  auth state/page issue detection
  client.rs                blocking HTTP client
tests/
  parser.rs                parser, scanner, fixture-style and robustness tests
  client.rs                client protocol tests against a local test server
```

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo build --release --all-features
```

The previous Go repository's sanitized fixture collector
(`tools/fixture-collector`) is intentionally not included; tests in this port
are fully self-contained and perform no external network requests.

## Differences from the Go API

- Functions and fields use Rust `snake_case` naming; `Result` replaces Go's
  `(value, error)` pairs. Go's `errors.Is` becomes `err.is(ErrorKind::...)`.
- The client is blocking (no `context.Context` parameter); per-attempt
  timeouts, retry limits and request spacing are configured on `Config`.
- Custom transports are not injectable; tests use a local TCP server, and
  proxies are configured through `Config::proxy`.
- `MyTagsSnapshot` redacts credentials through `Debug` and `Display` rather
  than `String`/`GoString`.
