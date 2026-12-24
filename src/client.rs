//! Concurrency-safe E-Hentai / ExHentai HTTP client.
//!
//! The client wraps a blocking `reqwest` client with cookie handling,
//! same-origin redirect enforcement, bounded retries, rate limiting,
//! per-attempt timeouts, response size limits, typed errors, authentication
//! checks and automatic parser dispatch.

use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use reqwest::blocking::{Client as HttpClient, Response};
use reqwest::header::SET_COOKIE;
use reqwest::redirect::Policy;
use reqwest::Method;
use url::Url;

use crate::auth::{
    auth_error, check_page_content_impl, detect_page_issue, error_for_issue, has_my_tags_markers,
    missing_page_error, status_for_issue, AuthState, AuthStatus, PageIssue,
};
use crate::errors::{Error, ErrorKind, Result};
use crate::gallery_details_parse::parse_gallery_detail_document;
use crate::gallery_parse::parse_gallery_document_detailed;
use crate::image_parse::{build_nl_fallback_url, parse_page_image_document};
use crate::listpage::scan_list_page;
use crate::mytags_parse::parse_my_tags;
use crate::parse::{build_category_filter, parse_i64_exact};
use crate::search::build_search_query;
use crate::torrents_parse::{parse_gallery_torrent_info_document, parse_gallery_torrents_document};
use crate::types::{
    encode_pairs, GalleryDetail, GalleryPages, GalleryTorrent, Image, ListPage, ListingOptions,
    MyTagsSnapshot, Query, SearchOptions, Site, TorrentInfo,
};

/// Default per-attempt timeout. A zero timeout disables the deadline.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Default number of retries after the first attempt.
pub const DEFAULT_MAX_RETRIES: i32 = 2;
/// Default base exponential backoff between retries.
pub const DEFAULT_RETRY_DELAY: Duration = Duration::from_millis(200);
/// Default minimum spacing between request starts.
pub const DEFAULT_REQUEST_INTERVAL: Duration = Duration::from_secs(1);
/// Default response body cap (10 MiB).
pub const DEFAULT_MAX_RESPONSE_BYTES: u64 = 10 << 20;
/// Default User-Agent header.
pub const DEFAULT_USER_AGENT: &str =
    "e-hentai-parser/1.0 (+https://github.com/yusgsysh/e-hentai-parser-rs)";

const MAX_RETRIES_LIMIT: i32 = 10;
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);
const MAX_REDIRECTS: usize = 5;
const MAX_COOKIE_BYTES: usize = 8 << 10;
/// List-layout selector cookie forced on every request. `dm_2` is the
/// Extended layout, which is the layout this SDK is adapted to.
const LAYOUT_COOKIE_NAME: &str = "sl";
const LAYOUT_COOKIE_VALUE: &str = "dm_2";

/// Custom redirect callback. It runs after the built-in max-hop and
/// same-origin checks.
pub type RedirectCallback = Arc<dyn Fn(&Url, &[Url]) -> Result<()> + Send + Sync>;

/// A small cookie store keyed by cookie name. Cookies are sent only to the
/// client's configured origin. The list layout cookie is always pinned to
/// Extended (`sl=dm_2`) so parser output stays consistent.
#[derive(Clone)]
pub struct CookieJar {
    cookies: Arc<Mutex<HashMap<String, String>>>,
}

impl Default for CookieJar {
    fn default() -> Self {
        let jar = Self {
            cookies: Arc::new(Mutex::new(HashMap::new())),
        };
        jar.set(LAYOUT_COOKIE_NAME, LAYOUT_COOKIE_VALUE);
        jar
    }
}

impl CookieJar {
    /// Creates a cookie jar pinned to the Extended list layout.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a cookie value. The layout selector cookie is always pinned to
    /// `sl=dm_2`.
    pub fn set(&self, name: impl Into<String>, value: impl Into<String>) {
        let name = name.into();
        let value = if name == LAYOUT_COOKIE_NAME {
            LAYOUT_COOKIE_VALUE.to_string()
        } else {
            value.into()
        };
        let mut map = lock_recover(&self.cookies);
        map.insert(name, value);
    }

    /// Parses and stores a raw `Cookie` header value (`name=value; ...`).
    pub fn set_raw(&self, raw: &str) -> Result<()> {
        let pairs = parse_cookie_header(raw)?;
        let mut map = lock_recover(&self.cookies);
        for (name, value) in pairs {
            let value = if name == LAYOUT_COOKIE_NAME {
                LAYOUT_COOKIE_VALUE.to_string()
            } else {
                value
            };
            map.insert(name, value);
        }
        Ok(())
    }

    /// Returns the value of a stored cookie.
    pub fn get(&self, name: &str) -> Option<String> {
        let map = lock_recover(&self.cookies);
        map.get(name).cloned()
    }

    /// Returns the `Cookie` header value for the stored cookies, always
    /// including the pinned Extended layout cookie (`sl=dm_2`).
    pub fn header_value(&self) -> String {
        let map = lock_recover(&self.cookies);
        let mut items: Vec<(&String, &String)> = map
            .iter()
            .filter(|(k, _)| k.as_str() != LAYOUT_COOKIE_NAME)
            .collect();
        let pinned_name = LAYOUT_COOKIE_NAME.to_string();
        let pinned_value = LAYOUT_COOKIE_VALUE.to_string();
        let mut rendered: Vec<(String, String)> = items
            .drain(..)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        rendered.push((pinned_name, pinned_value));
        rendered.sort_by(|a, b| a.0.cmp(&b.0));
        rendered
            .into_iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn update_from_set_cookie(&self, value: &str) {
        let Some(first) = value.split(';').next() else {
            return;
        };
        let Some((name, val)) = first.split_once('=') else {
            return;
        };
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        self.set(name, val.trim());
    }
}

impl std::fmt::Debug for CookieJar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let map = lock_recover(&self.cookies);
        let mut names: Vec<&String> = map.keys().collect();
        names.sort();
        f.debug_struct("CookieJar").field("names", &names).finish()
    }
}

fn lock_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Configures a [`Client`]. The zero configuration is represented by
/// [`Config::default`], which talks to E-Hentai with the default timeout,
/// retry, rate-limit and size limits.
pub struct Config {
    pub site: Site,

    /// Overrides the canonical origin. It must use `http` or `https` and must
    /// not contain userinfo, query, fragment or a path.
    pub base_url: Option<Url>,

    /// Routes requests through this HTTP/HTTPS/SOCKS proxy.
    pub proxy: Option<Url>,

    /// Raw `Cookie` header value (`ipb_member_id=...; ipb_pass_hash=...; ...`).
    /// The crate never reads environment variables itself.
    pub cookie: String,

    /// Optional external cookie jar. When absent a fresh jar is created.
    pub cookie_jar: Option<CookieJar>,

    /// Overrides the default User-Agent when non-empty.
    pub user_agent: String,

    /// Bounds each HTTP attempt, including response body reading. A zero
    /// duration disables the per-request deadline.
    pub timeout: Duration,

    /// Number of retries after the first attempt. A negative value disables
    /// retries.
    pub max_retries: i32,

    /// Base exponential backoff between retries.
    pub retry_delay: Duration,

    /// Minimum spacing between request starts. A zero duration disables
    /// client-side request spacing.
    pub request_interval: Duration,

    /// Caps each response body. Must be positive.
    pub max_response_bytes: u64,

    /// Optional additional redirect policy. The default same-origin and
    /// max-five-hop checks always run first.
    pub check_redirect: Option<RedirectCallback>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            site: Site::EHentai,
            base_url: None,
            proxy: None,
            cookie: String::new(),
            cookie_jar: None,
            user_agent: String::new(),
            timeout: DEFAULT_TIMEOUT,
            max_retries: DEFAULT_MAX_RETRIES,
            retry_delay: DEFAULT_RETRY_DELAY,
            request_interval: DEFAULT_REQUEST_INTERVAL,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
            check_redirect: None,
        }
    }
}

struct RateLimiter {
    interval: Duration,
    next: Instant,
}

/// A concurrency-safe E-Hentai / ExHentai SDK client.
pub struct Client {
    site: Site,
    base_url: Url,
    http: HttpClient,
    user_agent: String,
    max_retries: i32,
    retry_delay: Duration,
    max_bytes: u64,
    limiter: Arc<Mutex<RateLimiter>>,
    jar: CookieJar,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("site", &self.site)
            .field("base_url", &self.base_url.as_str())
            .finish()
    }
}

/// Validates `cfg`, prepares HTTP plumbing and returns a [`Client`]. It
/// performs no network requests.
pub fn new_client(cfg: Config) -> Result<Client> {
    let base_default = cfg
        .site
        .base_url()
        .parse::<Url>()
        .map_err(|err| Error::invalid_config(format!("invalid default base URL: {}", err)))?;
    let base_url = match cfg.base_url {
        Some(url) => {
            let mut url = url;
            validate_base_url(&mut url)?;
            url
        }
        None => {
            let mut url = base_default;
            url.set_path("/");
            url
        }
    };

    let max_retries = if cfg.max_retries < 0 {
        0
    } else {
        cfg.max_retries
    };
    if max_retries > MAX_RETRIES_LIMIT {
        return Err(Error::invalid_config(format!(
            "max_retries {} exceeds limit {}",
            max_retries, MAX_RETRIES_LIMIT
        )));
    }
    if cfg.max_response_bytes == 0 {
        return Err(Error::invalid_config("max_response_bytes must be positive"));
    }
    let user_agent = {
        let trimmed = cfg.user_agent.trim();
        if trimmed.is_empty() {
            DEFAULT_USER_AGENT.to_string()
        } else {
            trimmed.to_string()
        }
    };

    if let Some(proxy) = &cfg.proxy {
        validate_proxy_url(proxy)?;
    }

    let jar = cfg.cookie_jar.unwrap_or_default();
    if !cfg.cookie.trim().is_empty() {
        let pairs = parse_cookie_header(&cfg.cookie)?;
        for (name, value) in pairs {
            jar.set(name, value);
        }
    }

    let policy = build_redirect_policy(base_url.clone(), cfg.check_redirect.clone());

    let mut builder = HttpClient::builder().redirect(policy);
    if !cfg.timeout.is_zero() {
        builder = builder.timeout(cfg.timeout);
    }
    if let Some(proxy) = &cfg.proxy {
        let proxy_obj = reqwest::Proxy::all(proxy.as_str())
            .map_err(|err| Error::invalid_config(format!("invalid proxy URL: {}", err)))?;
        builder = builder.proxy(proxy_obj);
    }
    let http = builder
        .build()
        .map_err(|err| Error::invalid_config(format!("build HTTP client: {}", err)))?;

    Ok(Client {
        site: cfg.site,
        base_url,
        http,
        user_agent,
        max_retries,
        retry_delay: cfg.retry_delay,
        max_bytes: cfg.max_response_bytes,
        limiter: Arc::new(Mutex::new(RateLimiter {
            interval: cfg.request_interval,
            next: Instant::now(),
        })),
        jar,
    })
}

fn validate_base_url(url: &mut Url) -> Result<()> {
    match url.host_str() {
        Some(host) if !host.is_empty() => {}
        _ => {
            return Err(Error::invalid_config("base URL must include a host"));
        }
    }
    match url.scheme() {
        "http" | "https" => {}
        _ => {
            return Err(Error::invalid_config(
                "base URL scheme must be http or https",
            ));
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::invalid_config("base URL must not contain userinfo"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(Error::invalid_config(
            "base URL must not contain query or fragment",
        ));
    }
    if !url.path().is_empty() && url.path() != "/" {
        return Err(Error::invalid_config("base URL must not contain a path"));
    }
    url.set_path("/");
    url.set_query(None);
    url.set_fragment(None);
    Ok(())
}

fn validate_proxy_url(url: &Url) -> Result<()> {
    match url.host_str() {
        Some(host) if !host.is_empty() => {}
        _ => return Err(Error::invalid_config("proxy URL must include a host")),
    }
    match url.scheme() {
        "http" | "https" | "socks5" | "socks5h" => Ok(()),
        scheme => Err(Error::invalid_config(format!(
            "unsupported proxy scheme {:?}",
            scheme
        ))),
    }
}

fn parse_cookie_header(raw: &str) -> Result<Vec<(String, String)>> {
    let cookie = raw.trim();
    if cookie.is_empty() {
        return Err(Error::invalid_config("cookie is empty"));
    }
    if cookie.len() > MAX_COOKIE_BYTES {
        return Err(Error::invalid_config(format!(
            "cookie exceeds {} bytes",
            MAX_COOKIE_BYTES
        )));
    }
    if cookie.contains(['\r', '\n', '\0']) {
        return Err(Error::invalid_config(
            "cookie contains a forbidden newline or NUL byte",
        ));
    }
    let mut pairs = 0usize;
    for part in cookie.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part.split_once('=') {
            Some((name, _)) if !name.trim().is_empty() => pairs += 1,
            _ => {
                return Err(Error::invalid_config(
                    "cookie must contain name=value pairs separated by ';'",
                ));
            }
        }
    }
    if pairs == 0 {
        return Err(Error::invalid_config(
            "cookie must contain at least one name=value pair",
        ));
    }
    let mut out = Vec::with_capacity(pairs);
    for part in cookie.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((name, value)) = part.split_once('=') {
            let name = name.trim();
            if name.is_empty() {
                return Err(Error::invalid_config("cookie contains an empty name"));
            }
            out.push((name.to_string(), value.trim().to_string()));
        }
    }
    Ok(out)
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str().map(|h| h.to_ascii_lowercase())
            == b.host_str().map(|h| h.to_ascii_lowercase())
        && a.port() == b.port()
}

fn build_redirect_policy(base: Url, callback: Option<RedirectCallback>) -> Policy {
    Policy::custom(move |attempt| {
        let previous: Vec<Url> = attempt.previous().to_vec();
        if previous.len() >= MAX_REDIRECTS {
            return attempt.error(Error::new(
                ErrorKind::TooManyRedirects,
                format!("ehentai: too many redirects: limit {}", MAX_REDIRECTS),
            ));
        }
        let target = attempt.url().clone();
        if !target.username().is_empty() || target.password().is_some() {
            return attempt.error(Error::new(
                ErrorKind::CrossOriginRedirect,
                "ehentai: cross-origin redirect blocked: redirect target contains userinfo",
            ));
        }
        if !same_origin(&target, &base) {
            return attempt.error(Error::new(
                ErrorKind::CrossOriginRedirect,
                format!(
                    "ehentai: cross-origin redirect blocked: redirected to {}",
                    sanitize_url(target.as_str())
                ),
            ));
        }
        if let Some(cb) = &callback {
            if let Err(err) = cb(&target, &previous) {
                return attempt.error(err);
            }
        }
        attempt.follow()
    })
}

struct PageResponse {
    body: Vec<u8>,
    status: u16,
    final_url: Url,
}

fn wait_rate_limit(limiter: &Mutex<RateLimiter>) {
    let wait = {
        let mut l = lock_recover(limiter);
        if l.interval.is_zero() {
            return;
        }
        let now = Instant::now();
        if l.next < now {
            l.next = now;
        }
        let wait = l.next.saturating_duration_since(now);
        l.next = l.next.checked_add(l.interval).unwrap_or(now + l.interval);
        wait
    };
    if !wait.is_zero() {
        std::thread::sleep(wait);
    }
}

fn extract_our_error(err: &(dyn std::error::Error + 'static)) -> Option<Error> {
    if let Some(our) = err.downcast_ref::<Error>() {
        return Some(our.clone());
    }
    let mut source = err.source();
    while let Some(e) = source {
        if let Some(our) = e.downcast_ref::<Error>() {
            return Some(our.clone());
        }
        source = e.source();
    }
    None
}

fn classify_transport_error(
    err: reqwest::Error,
    method: &Method,
    safe_url: &str,
) -> (Error, bool, Duration) {
    if let Some(our) = extract_our_error(&err) {
        if our.is(ErrorKind::CrossOriginRedirect)
            || our.is(ErrorKind::TooManyRedirects)
            || our.is(ErrorKind::InvalidUrl)
        {
            return (our, false, Duration::ZERO);
        }
    }
    let text = err.to_string();
    if text.contains("cross-origin redirect blocked") {
        return (
            Error::new(ErrorKind::CrossOriginRedirect, text),
            false,
            Duration::ZERO,
        );
    }
    if err.is_redirect() || text.contains("too many redirects") {
        return (
            Error::new(ErrorKind::TooManyRedirects, text),
            false,
            Duration::ZERO,
        );
    }
    if err.is_timeout() {
        return (
            Error::new(
                ErrorKind::Timeout,
                format!(
                    "ehentai: {} {}: request timed out",
                    method.as_str(),
                    safe_url
                ),
            ),
            false,
            Duration::ZERO,
        );
    }
    (
        Error::new(
            ErrorKind::Network,
            format!("ehentai: {} {}: {}", method.as_str(), safe_url, text),
        ),
        true,
        Duration::ZERO,
    )
}

fn retryable_status(code: u16) -> bool {
    matches!(code, 408 | 429 | 500 | 502 | 503 | 504)
}

fn parse_retry_after(value: &str) -> Duration {
    let value = value.trim();
    if value.is_empty() {
        return Duration::ZERO;
    }
    if let Ok(secs) = value.parse::<i64>() {
        if secs <= 0 {
            return Duration::ZERO;
        }
        return Duration::from_secs(secs as u64);
    }
    if let Ok(time) = httpdate::parse_http_date(value) {
        match time.duration_since(SystemTime::now()) {
            Ok(delay) => return delay,
            Err(_) => return Duration::ZERO,
        }
    }
    Duration::ZERO
}

impl Client {
    fn do_request(
        &self,
        method: Method,
        target: &Url,
        body: Option<&[u8]>,
        content_type: Option<&str>,
    ) -> Result<PageResponse> {
        let attempts = self.max_retries.max(0) + 1;
        let mut last_err: Option<Error> = None;
        for attempt in 0..attempts {
            match self.do_once(method.clone(), target, body, content_type) {
                Ok(res) => return Ok(res),
                Err((err, retryable, retry_after)) => {
                    last_err = Some(err.clone());
                    if !retryable || attempt + 1 >= attempts {
                        return Err(err);
                    }
                    let mut delay = self.retry_delay;
                    if attempt > 0 {
                        let factor = 1u32.checked_shl(attempt as u32).unwrap_or(u32::MAX);
                        delay = self
                            .retry_delay
                            .checked_mul(factor)
                            .unwrap_or(Duration::MAX);
                    }
                    if delay.is_zero() || delay > MAX_RETRY_AFTER {
                        delay = self.retry_delay;
                    }
                    if retry_after > delay {
                        delay = retry_after;
                    }
                    if delay > MAX_RETRY_AFTER {
                        return Err(last_err.unwrap_or(err));
                    }
                    if !delay.is_zero() {
                        std::thread::sleep(delay);
                    }
                }
            }
        }
        Err(last_err.unwrap_or_else(|| Error::new(ErrorKind::Network, "ehentai: request failed")))
    }

    fn do_once(
        &self,
        method: Method,
        target: &Url,
        body: Option<&[u8]>,
        content_type: Option<&str>,
    ) -> std::result::Result<PageResponse, (Error, bool, Duration)> {
        wait_rate_limit(&self.limiter);
        let safe_url = sanitize_url(target.as_str());
        let mut req = self
            .http
            .request(method.clone(), target.clone())
            .header("Accept", "text/html,application/xhtml+xml;q=0.9,*/*;q=0.1")
            .header("Accept-Language", "en-US,en;q=0.8")
            .header("User-Agent", self.user_agent.as_str());
        let cookie = self.jar.header_value();
        if !cookie.is_empty() {
            req = req.header("Cookie", cookie.as_str());
        }
        if let Some(body) = body {
            req = req
                .header(
                    "Content-Type",
                    content_type.unwrap_or("application/x-www-form-urlencoded"),
                )
                .body(body.to_vec());
        }

        let resp: Response = req
            .send()
            .map_err(|err| classify_transport_error(err, &method, &safe_url))?;

        let status = resp.status().as_u16();
        if status != 200 {
            let retry_after = resp
                .headers()
                .get("Retry-After")
                .and_then(|value| value.to_str().ok())
                .map(parse_retry_after)
                .unwrap_or(Duration::ZERO);
            let retryable = retryable_status(status);
            let err = Error::http_status(status, method.as_str(), &safe_url);
            return Err((err, retryable, retry_after));
        }

        let final_url = resp.url().clone();
        let set_cookies: Vec<String> = resp
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok().map(|s| s.to_string()))
            .collect();
        for value in set_cookies {
            self.jar.update_from_set_cookie(&value);
        }

        let mut body_out: Vec<u8> = Vec::new();
        let limit = self.max_bytes.saturating_add(1);
        let mut limited = resp.take(limit);
        if let Err(err) = limited.read_to_end(&mut body_out) {
            let timeout = matches!(
                err.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            );
            let kind = if timeout {
                ErrorKind::Timeout
            } else {
                ErrorKind::Network
            };
            let wrapped = Error::new(
                kind,
                format!("ehentai: {} {}: {}", method.as_str(), safe_url, err),
            );
            return Err((wrapped, !timeout, Duration::ZERO));
        }
        if body_out.len() as u64 > self.max_bytes {
            return Err((
                Error::new(
                    ErrorKind::ResponseTooLarge,
                    format!("ehentai: response exceeds {} bytes", self.max_bytes),
                ),
                false,
                Duration::ZERO,
            ));
        }
        Ok(PageResponse {
            body: body_out,
            status,
            final_url,
        })
    }

    fn check_page_content(&self, data: &[u8]) -> Result<()> {
        check_page_content_impl(data, self.site)
    }

    fn resolve_path(&self, path: &str, pairs: &[(String, String)]) -> Url {
        let mut u = self.base_url.clone();
        u.set_path(path);
        u.set_fragment(None);
        if pairs.is_empty() {
            u.set_query(None);
        } else {
            u.set_query(Some(&encode_pairs(pairs)));
        }
        u
    }

    fn resolve_ref(&self, raw: &str) -> Result<Url> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(Error::invalid_argument("empty URL"));
        }
        let u = self
            .base_url
            .join(raw)
            .map_err(|_| Error::invalid_url("malformed URL"))?;
        if !u.username().is_empty() || u.password().is_some() {
            return Err(Error::invalid_url("URL must not contain userinfo"));
        }
        if u.fragment().is_some_and(|f| !f.is_empty()) {
            return Err(Error::invalid_url("URL must not contain a fragment"));
        }
        if !u.scheme().eq_ignore_ascii_case(self.base_url.scheme())
            || !same_origin(&u, &self.base_url)
        {
            let host = match self.base_url.port() {
                Some(port) => format!("{}:{}", self.base_url.host_str().unwrap_or(""), port),
                None => self.base_url.host_str().unwrap_or("").to_string(),
            };
            return Err(Error::invalid_url(format!(
                "URL must target {}://{}",
                self.base_url.scheme(),
                host
            )));
        }
        for (key, _) in u.query_pairs() {
            if sensitive_query_key(&key) {
                return Err(Error::invalid_url(format!(
                    "URL contains sensitive query parameter {:?}",
                    key
                )));
            }
        }
        Ok(u)
    }

    fn resolve_gallery_ref(&self, raw: &str) -> Result<Url> {
        let u = self.resolve_ref(raw)?;
        validate_gallery_query(&u)?;
        parse_gallery_path(&u)?;
        Ok(u)
    }

    fn resolve_image_ref(&self, raw: &str) -> Result<Url> {
        let u = self.resolve_ref(raw)?;
        let path = u.path();
        let stripped = path.strip_suffix('/').unwrap_or(path);
        let stripped = stripped.strip_prefix('/').unwrap_or(stripped);
        let parts: Vec<&str> = stripped.split('/').collect();
        if parts.len() != 3 || parts[0] != "s" || parts[1].is_empty() || parts[2].is_empty() {
            return Err(Error::invalid_url(
                "image URL must look like /s/<token>/<gallery-id>-<page>",
            ));
        }
        if !parts[1].chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::invalid_url("invalid image token"));
        }
        let Some((gid_str, page)) = parts[2].split_once('-') else {
            return Err(Error::invalid_url(
                "image URL must look like /s/<token>/<gallery-id>-<page>",
            ));
        };
        if !is_digits(gid_str) || !is_digits(page) {
            return Err(Error::invalid_url(
                "image URL must look like /s/<token>/<gallery-id>-<page>",
            ));
        }
        let gid = parse_i64_exact(gid_str).unwrap_or(0);
        if gid <= 0 {
            return Err(Error::invalid_url("invalid gallery id in image URL"));
        }
        Ok(u)
    }

    fn build_gallery_url(&self, gallery_id: i64, token: &str) -> Result<Url> {
        if gallery_id <= 0 {
            return Err(Error::invalid_argument("gallery id must be positive"));
        }
        if token.is_empty() {
            return Err(Error::invalid_argument("gallery token is required"));
        }
        if !token.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::invalid_argument(
                "gallery token contains invalid characters",
            ));
        }
        Ok(self.resolve_path(&format!("/g/{}/{}/", gallery_id, token), &[]))
    }

    /// Returns the configured site.
    pub fn site(&self) -> Site {
        self.site
    }

    /// Returns the client's effective origin.
    pub fn base_url(&self) -> Url {
        self.base_url.clone()
    }

    /// Fetches a gallery detail page and parses it.
    pub fn get_gallery(&self, gallery_url: &str) -> Result<GalleryDetail> {
        let target = self.resolve_gallery_ref(gallery_url)?;
        let res = self.do_request(Method::GET, &target, None, None)?;
        let (detail, class, meta, perr) = parse_gallery_detail_document(target.as_str(), &res.body);
        if let Some(err) = perr {
            self.check_page_content(&res.body)?;
            return Err(err);
        }
        match class {
            crate::types::DetailClass::IPBanned => {
                return Err(
                    error_for_issue(PageIssue::IpBanned, self.site).unwrap_or_else(|| {
                        Error::new(ErrorKind::IpBanned, "ehentai: IP temporarily banned")
                    }),
                );
            }
            crate::types::DetailClass::SadPanda => {
                return Err(
                    error_for_issue(PageIssue::SadPanda, self.site).unwrap_or_else(|| {
                        Error::new(
                            ErrorKind::NotAuthenticated,
                            "ehentai: sad panda rejection page",
                        )
                    }),
                );
            }
            crate::types::DetailClass::ParseError => {
                return Err(Error::parse_kind(
                    "gallery detail",
                    ErrorKind::Parse,
                    "tokenizer failed",
                ));
            }
            crate::types::DetailClass::Ok => {}
        }
        if !meta.saw_marker {
            self.check_page_content(&res.body)?;
            return Err(missing_page_error(&res.body, "gallery detail", self.site));
        }
        Ok(detail)
    }

    /// Fetches a gallery detail page for `gallery_id` and `token` on the
    /// client's configured site.
    pub fn get_gallery_by_id(&self, gallery_id: i64, token: &str) -> Result<GalleryDetail> {
        let target = self.build_gallery_url(gallery_id, token)?;
        self.get_gallery(target.as_str())
    }

    /// Fetches a gallery page-list document and returns the page links, their
    /// sprite thumbnail geometry and the total image count.
    pub fn get_gallery_pages(&self, gallery_url: &str) -> Result<GalleryPages> {
        let target = self.resolve_gallery_ref(gallery_url)?;
        let res = self.do_request(Method::GET, &target, None, None)?;
        let (total, urls, thumbs, saw_gdt, perr) = parse_gallery_document_detailed(&res.body);
        if let Some(err) = perr {
            self.check_page_content(&res.body)?;
            return Err(err);
        }
        if !saw_gdt && total == 0 && urls.is_empty() {
            self.check_page_content(&res.body)?;
            return Err(missing_page_error(&res.body, "gallery pages", self.site));
        }
        Ok(GalleryPages {
            gallery_url: target.to_string(),
            total,
            page_urls: urls,
            thumbnails: thumbs,
        })
    }

    /// Fetches an image page and returns its full-size image URL, onclick
    /// handler and `nl()` fallback URL.
    pub fn get_image(&self, image_url: &str) -> Result<Image> {
        let target = self.resolve_image_ref(image_url)?;
        let res = self.do_request(Method::GET, &target, None, None)?;
        let (img_url, onclick, ok, perr) = parse_page_image_document(&res.body);
        if let Some(err) = perr {
            self.check_page_content(&res.body)?;
            return Err(err);
        }
        if !ok {
            self.check_page_content(&res.body)?;
            return Err(missing_page_error(&res.body, "image", self.site));
        }
        let fallback = build_nl_fallback_url(target.as_str(), &onclick);
        Ok(Image {
            page_url: target.to_string(),
            image_url: img_url,
            onclick,
            nl_fallback_url: fallback,
        })
    }

    /// Fetches the gallery torrents page derived from `gallery_url`.
    pub fn get_torrents(&self, gallery_url: &str) -> Result<Vec<GalleryTorrent>> {
        let target = self.resolve_gallery_ref(gallery_url)?;
        let (gid, token) = parse_gallery_path(&target)?;
        let pairs = vec![
            ("gid".to_string(), gid.to_string()),
            ("t".to_string(), token),
        ];
        let torrents_url = self.resolve_path("/gallerytorrents.php", &pairs);
        let res = self.do_request(Method::GET, &torrents_url, None, None)?;
        let (torrents, saw_marker, perr) = parse_gallery_torrents_document(&res.body);
        if let Some(err) = perr {
            self.check_page_content(&res.body)?;
            return Err(err);
        }
        if !saw_marker {
            self.check_page_content(&res.body)?;
            return Err(missing_page_error(&res.body, "torrents", self.site));
        }
        Ok(torrents)
    }

    /// Fetches the expanded "Information" view for one torrent of a gallery.
    pub fn get_torrent_info(&self, gallery_url: &str, gtid: &str) -> Result<TorrentInfo> {
        let target = self.resolve_gallery_ref(gallery_url)?;
        let (gid, token) = parse_gallery_path(&target)?;
        let gtid = normalize_torrent_id(gtid)?;
        let pairs = vec![
            ("gid".to_string(), gid.to_string()),
            ("t".to_string(), token),
        ];
        let torrents_url = self.resolve_path("/gallerytorrents.php", &pairs);
        let form = vec![
            ("gtid".to_string(), gtid),
            ("torrent_info".to_string(), "Information".to_string()),
        ];
        let body = encode_pairs(&form);
        let res = self.do_request(
            Method::POST,
            &torrents_url,
            Some(body.as_bytes()),
            Some("application/x-www-form-urlencoded"),
        )?;
        let (info, saw_marker, perr) = parse_gallery_torrent_info_document(&res.body);
        if let Some(err) = perr {
            self.check_page_content(&res.body)?;
            return Err(err);
        }
        if !saw_marker {
            self.check_page_content(&res.body)?;
            return Err(missing_page_error(&res.body, "torrent info", self.site));
        }
        Ok(info)
    }

    /// Fetches and parses the authenticated `/mytags` page.
    pub fn get_my_tags(&self) -> Result<MyTagsSnapshot> {
        let target = self.resolve_path("/mytags", &[]);
        let res = self.do_request(Method::GET, &target, None, None)?;
        if res.final_url.path() != "/mytags" && res.final_url.path() != "/mytags/" {
            return Err(auth_error(
                AuthState::NotLoggedIn,
                "redirected away from /mytags",
                vec![ErrorKind::NotAuthenticated],
            ));
        }
        match parse_my_tags(&res.body) {
            Ok(snap) => Ok(snap),
            Err(perr) => {
                self.check_page_content(&res.body)?;
                if perr.is(ErrorKind::MissingCredentials) {
                    if !has_my_tags_markers(&res.body) {
                        if self.site == Site::ExHentai {
                            return Err(auth_error(
                                AuthState::SessionExpired,
                                "response is not a My Tags page",
                                vec![ErrorKind::SessionExpired, ErrorKind::NotAuthenticated],
                            ));
                        }
                        return Err(auth_error(
                            AuthState::NotLoggedIn,
                            "response is not a My Tags page",
                            vec![ErrorKind::NotAuthenticated],
                        ));
                    }
                    return Err(Error::parse_wrap("my tags", perr));
                }
                if perr.is(ErrorKind::EmptyInput) {
                    return Err(error_for_issue(PageIssue::Empty, self.site).unwrap_or_else(
                        || Error::new(ErrorKind::NotAuthenticated, "ehentai: empty response"),
                    ));
                }
                Err(perr)
            }
        }
    }

    /// Fetches a search page built from `options`.
    pub fn search(&self, options: Option<&SearchOptions>) -> Result<ListPage> {
        let keyword: &str = match options {
            Some(opts) => opts.keyword.as_str(),
            None => "",
        };
        let cats: &[String] = match options {
            Some(opts) => opts.categories.as_slice(),
            None => &[],
        };
        let q = build_search_query(keyword, cats, options);
        let target = self.resolve_path("/", q.pairs());
        self.fetch_list_page(&target, true)
    }

    /// Fetches a same-origin search/listing pagination URL and parses it as a
    /// search page.
    pub fn get_search_page(&self, page_url: &str) -> Result<ListPage> {
        let target = self.resolve_ref(page_url)?;
        self.fetch_list_page(&target, true)
    }

    /// Fetches the front-page or filtered gallery listing.
    pub fn get_gallery_listing(&self, options: Option<&ListingOptions>) -> Result<ListPage> {
        let mut q = Query::new();
        if let Some(opts) = options {
            if !opts.categories.is_empty() {
                let cat = build_category_filter(&opts.categories);
                if !cat.is_empty() {
                    q.set("f_cats", cat);
                }
            }
            opts.nav.apply(&mut q);
        }
        let target = self.resolve_path("/", q.pairs());
        self.fetch_list_page(&target, false)
    }

    /// Fetches a same-origin listing pagination URL and parses it as a
    /// listing.
    pub fn get_listing_page(&self, page_url: &str) -> Result<ListPage> {
        let target = self.resolve_ref(page_url)?;
        self.fetch_list_page(&target, false)
    }

    fn fetch_list_page(&self, target: &Url, search: bool) -> Result<ListPage> {
        let res = self.do_request(Method::GET, target, None, None)?;
        let p = scan_list_page(&res.body, search);
        if let Some(err) = p.err.clone() {
            self.check_page_content(&res.body)?;
            return Err(err);
        }
        let selected = p.selected();
        let found = selected.is_some();
        let results = selected.unwrap_or_default();
        let page = ListPage {
            results,
            results_found: found,
            nav: p.nav,
            next_url: p.next_url,
            search_total: p.search_total,
            search_total_ok: p.search_total_ok,
            no_hits: p.no_hits,
        };
        if search {
            if !found && !p.search_text_found && !p.search_total_ok && page.no_hits.is_empty() {
                self.check_page_content(&res.body)?;
                return Err(missing_page_error(&res.body, "search results", self.site));
            }
            return Ok(page);
        }
        if !found {
            self.check_page_content(&res.body)?;
            return Err(missing_page_error(&res.body, "gallery listing", self.site));
        }
        Ok(page)
    }

    /// Verifies the session against the real `/mytags` page.
    pub fn check_auth(&self) -> Result<AuthStatus> {
        let target = self.resolve_path("/mytags", &[]);
        let res = match self.do_request(Method::GET, &target, None, None) {
            Ok(res) => res,
            Err(err) => {
                let mut st = AuthStatus {
                    authenticated: false,
                    state: AuthState::Unknown,
                    reason: String::new(),
                    site: self.site,
                    status_code: err.status_code(),
                    final_url: String::new(),
                };
                if err.is(ErrorKind::NotAuthenticated) {
                    st.state = AuthState::NotLoggedIn;
                    st.reason = "HTTP 401".to_string();
                    return Ok(st);
                }
                if err.is(ErrorKind::PermissionDenied) {
                    st.state = AuthState::PermissionDenied;
                    st.reason = "HTTP 403".to_string();
                    return Ok(st);
                }
                if err.is(ErrorKind::RateLimited) {
                    st.state = AuthState::RateLimited;
                    st.reason = "HTTP 429 or 503".to_string();
                    return Ok(st);
                }
                if err.is(ErrorKind::IpBanned) {
                    st.state = AuthState::IpBanned;
                    st.reason = "temporary IP ban".to_string();
                    return Ok(st);
                }
                if err.is(ErrorKind::AccessBlocked) {
                    st.state = AuthState::AccessBlocked;
                    st.reason = "access gate".to_string();
                    return Ok(st);
                }
                return Err(err);
            }
        };
        let mut st = AuthStatus {
            authenticated: false,
            state: AuthState::Unknown,
            reason: String::new(),
            site: self.site,
            status_code: Some(res.status),
            final_url: sanitize_url(res.final_url.as_str()),
        };
        if res.final_url.path() != "/mytags" && res.final_url.path() != "/mytags/" {
            st.state = AuthState::NotLoggedIn;
            st.reason = "redirected away from /mytags".to_string();
            return Ok(st);
        }
        let issue = detect_page_issue(&res.body);
        if issue != PageIssue::None {
            let (state, reason) = status_for_issue(issue);
            st.state = state;
            st.reason = reason.to_string();
            return Ok(st);
        }
        match parse_my_tags(&res.body) {
            Ok(_) => {
                st.authenticated = true;
                st.state = AuthState::Authenticated;
                Ok(st)
            }
            Err(err) => {
                if err.is(ErrorKind::Parse) || err.is(ErrorKind::EmptyInput) {
                    return Err(err);
                }
                if !has_my_tags_markers(&res.body) {
                    st.state = AuthState::NotLoggedIn;
                    st.reason = "response is not a My Tags page".to_string();
                    return Ok(st);
                }
                st.state = AuthState::Unknown;
                st.reason = "My Tags page did not contain account credentials".to_string();
                Ok(st)
            }
        }
    }

    /// Convenience wrapper around [`Client::check_auth`].
    pub fn is_authenticated(&self) -> Result<bool> {
        Ok(self.check_auth()?.authenticated)
    }
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn validate_gallery_query(u: &Url) -> Result<()> {
    let pairs: Vec<(String, String)> = u
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if pairs.is_empty() {
        return Ok(());
    }
    if pairs.len() == 1 && pairs[0].0 == "p" && is_digits(&pairs[0].1) {
        return Ok(());
    }
    Err(Error::invalid_url(
        "gallery URL accepts only an optional numeric p query parameter",
    ))
}

fn parse_gallery_path(u: &Url) -> Result<(i64, String)> {
    let path = u.path();
    let Some(rest) = path.strip_prefix("/g/") else {
        return Err(Error::invalid_url(
            "gallery URL must look like /g/<id>/<token>/",
        ));
    };
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.is_empty() {
        return Err(Error::invalid_url(
            "gallery URL must look like /g/<id>/<token>/",
        ));
    }
    let Some(slash) = rest.find('/') else {
        return Err(Error::invalid_url(
            "gallery URL must look like /g/<id>/<token>/",
        ));
    };
    if slash == 0 || slash >= rest.len() - 1 || rest[slash + 1..].contains('/') {
        return Err(Error::invalid_url(
            "gallery URL must look like /g/<id>/<token>/",
        ));
    }
    let id_part = &rest[..slash];
    let token = &rest[slash + 1..];
    if !is_digits(id_part) || token.is_empty() {
        return Err(Error::invalid_url(
            "gallery URL must look like /g/<id>/<token>/",
        ));
    }
    if !token.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(Error::invalid_url(
            "gallery URL must look like /g/<id>/<token>/",
        ));
    }
    let id = parse_i64_exact(id_part).ok_or_else(|| Error::invalid_url("invalid gallery id"))?;
    if id <= 0 {
        return Err(Error::invalid_url("invalid gallery id"));
    }
    Ok((id, token.to_string()))
}

fn normalize_torrent_id(raw: &str) -> Result<String> {
    let id = raw.trim();
    if id.is_empty() {
        return Err(Error::invalid_argument("torrent id is required"));
    }
    if id.len() > 64 {
        return Err(Error::invalid_argument("torrent id exceeds 64 characters"));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(Error::invalid_argument(
            "torrent id contains invalid characters",
        ));
    }
    Ok(id.to_string())
}

pub(crate) fn sensitive_query_key(key: &str) -> bool {
    let k = key.trim().to_ascii_lowercase();
    match k.as_str() {
        "cookie" | "authorization" | "auth" | "password" | "passwd" => true,
        "key" | "apikey" | "api_key" | "api-key" => true,
        "token" | "access_token" | "session" | "sessionid" | "sid" => true,
        "uid" | "userid" | "user" | "username" | "email" => true,
        "igneous" | "sk" | "cf_clearance" | "apiuid" => true,
        _ => k.starts_with("ipb_") || k.starts_with("csrf") || k.contains("secret"),
    }
}

/// Returns `raw` with userinfo, fragment and sensitive query values removed,
/// safe to include in errors and logs.
pub fn sanitize_url(raw: &str) -> String {
    let Ok(mut u) = Url::parse(raw) else {
        return "<invalid URL>".to_string();
    };
    let _ = u.set_username("");
    let _ = u.set_password(None);
    u.set_fragment(None);
    let query = u.query().map(|q| q.to_string());
    if let Some(query) = query {
        if !query.is_empty() {
            let pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes())
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            let mut ser = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in pairs {
                if sensitive_query_key(&k) {
                    ser.append_pair(&k, "REDACTED");
                } else {
                    ser.append_pair(&k, &v);
                }
            }
            u.set_query(Some(&ser.finish()));
        }
    }
    u.to_string()
}
