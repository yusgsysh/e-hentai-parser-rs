use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use e_hentai_parser::*;
use url::Url;

#[derive(Debug, Clone)]
struct Request {
    method: String,
    raw_target: String,
    path: String,
    query: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl Request {
    fn query_map(&self) -> HashMap<String, String> {
        url::form_urlencoded::parse(self.query.as_bytes())
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(|s| s.as_str())
    }
}

#[derive(Debug, Clone)]
struct TestResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl TestResponse {
    fn html(body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            headers: vec![(
                "Content-Type".to_string(),
                "text/html; charset=UTF-8".to_string(),
            )],
            body: body.into(),
        }
    }

    fn status(code: u16) -> Self {
        Self {
            status: code,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn redirect(location: &str) -> Self {
        Self {
            status: 302,
            headers: vec![("Location".to_string(), location.to_string())],
            body: Vec::new(),
        }
    }

    fn with_header(mut self, key: &str, value: &str) -> Self {
        self.headers.push((key.to_string(), value.to_string()));
        self
    }
}

struct TestServer {
    base_url: String,
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl TestServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(Request) -> TestResponse + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test listener");
        let port = listener.local_addr().expect("local addr").port();
        listener.set_nonblocking(true).expect("nonblocking");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let handler = Arc::new(handler);
        let handle = std::thread::spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                        handle_connection(&mut stream, &handler);
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base_url: format!("http://127.0.0.1:{}", port),
            port,
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn handle_connection<F>(stream: &mut TcpStream, handler: &Arc<F>)
where
    F: Fn(Request) -> TestResponse,
{
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        let n = match stream.read(&mut tmp) {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        buf.extend_from_slice(&tmp[..n]);
        if let Some(idx) = find_bytes(&buf, b"\r\n\r\n") {
            header_end = idx;
            break;
        }
        if buf.len() > 1 << 20 {
            return;
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let Some(first) = lines.next() else {
        return;
    };
    let mut parts = first.split_whitespace();
    let Some(method) = parts.next() else {
        return;
    };
    let Some(target) = parts.next() else {
        return;
    };
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let body_start = header_end + 4;
    while buf.len() < body_start + content_len {
        match stream.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
        }
    }
    let body = buf[body_start..buf.len().min(body_start + content_len)].to_vec();

    let (path, query) = if target.starts_with("http://") || target.starts_with("https://") {
        match Url::parse(target) {
            Ok(u) => (u.path().to_string(), u.query().unwrap_or("").to_string()),
            Err(_) => (target.to_string(), String::new()),
        }
    } else if let Some((p, q)) = target.split_once('?') {
        (p.to_string(), q.to_string())
    } else {
        (target.to_string(), String::new())
    };

    let req = Request {
        method: method.to_string(),
        raw_target: target.to_string(),
        path,
        query,
        headers,
        body,
    };
    let resp = handler(req);
    let reason = match resp.status {
        200 => "OK",
        301 => "Moved Permanently",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Status",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        resp.status,
        reason,
        resp.body.len()
    );
    for (key, value) in &resp.headers {
        head.push_str(&format!("{}: {}\r\n", key, value));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&resp.body);
    let _ = stream.flush();
}

fn test_config(server: &TestServer) -> Config {
    Config {
        site: Site::ExHentai,
        base_url: Some(Url::parse(&server.base_url).expect("base url")),
        request_interval: Duration::ZERO,
        max_retries: 0,
        retry_delay: Duration::from_millis(1),
        timeout: Duration::from_secs(5),
        ..Config::default()
    }
}

fn test_client(server: &TestServer) -> Client {
    new_client(test_config(server)).expect("client")
}

fn detail_html() -> Vec<u8> {
    let mut b = String::new();
    b.push_str(r#"<html><body>"#);
    b.push_str(r#"<div id="gd1"><div style="background:url(https://cdn.example/cover.jpg) -0px -0px no-repeat"></div></div>"#);
    b.push_str(r#"<div id="gn">Test Gallery</div><div id="gj">テスト</div>"#);
    b.push_str(r#"<div id="gdc"><div>Doujinshi</div></div>"#);
    b.push_str(r#"<div id="gdn"><a href="/uploader">uploader</a></div>"#);
    b.push_str(r#"<div id="gdd"><table><tbody>"#);
    for cell in [
        "2024-01-02 03:04",
        "0",
        "Visible",
        "Japanese <span>TR</span>",
        "12.3 MB",
        "24 pages",
        "99 times",
    ] {
        b.push_str(&format!(
            r#"<tr><td class="gdt1">label</td><td class="gdt2">{}</td></tr>"#,
            cell
        ));
    }
    b.push_str(r#"</tbody></table></div>"#);
    b.push_str(r#"<div id="rating_count">321</div><div id="rating_label">Average: 4.75</div>"#);
    b.push_str(r#"<div id="taglist"><table><tbody><tr><td>artist:</td><td><div><a href="/tag/0">tag-0</a></div></td></tr></tbody></table></div>"#);
    b.push_str(
        r##"<div id="gd5"><p><a href="#" onclick="return popUp('https://e-hentai.org/gallerytorrents.php?gid=1',610,590)">Torrent Download (7)</a></p></div>"##,
    );
    b.push_str(r#"</body></html>"#);
    b.into_bytes()
}

fn pages_html(count: usize) -> Vec<u8> {
    let mut b = String::new();
    b.push_str(r#"<html><body><div class="gpc">Showing 1 - 20 of 506 images</div><div id="gdt">"#);
    for i in 0..count {
        b.push_str(&format!(
            r#"<a href="https://exhentai.org/s/p{i}/4421660-{page}"><div><div style="width:200px;height:282px;background:transparent url(https://cdn.example/x.webp) -{x}px 0 no-repeat"></div></div></a>"#,
            i = i,
            page = i + 1,
            x = i * 200,
        ));
    }
    b.push_str(r#"</div></body></html>"#);
    b.into_bytes()
}

fn image_html() -> Vec<u8> {
    br#"<html><body><img id="img" src="https://cdn.example/full.jpg"><a id="loadfail" onclick="return nl('SZF-483294')">retry</a></body></html>"#.to_vec()
}

fn torrents_html() -> Vec<u8> {
    let mut b = String::new();
    b.push_str(r#"<html><body><div id="torrentinfo"><form>"#);
    for i in 1..=2 {
        b.push_str(&format!(
            r#"<div><input type="hidden" name="gtid" value="{i}" />
<table><tr><td><span>Posted:</span> 2026-10-02 06:30</td><td><span>Size:</span> 42.13 MiB</td>
<td><span>Seeds:</span> 8</td><td><span>Peers:</span> 4</td><td><span>Downloads:</span> 12</td>
<td><span>Uploader:</span> someone</td></tr>
<tr><td><a href="https://exhentai.org/torrent/{i}/t{i}.torrent">  Torrent {i}.torrent  </a></td></tr>
</table></div>"#,
            i = i
        ));
    }
    b.push_str(r#"</form></div></body></html>"#);
    b.into_bytes()
}

const TORRENT_INFO_HTML: &str = r#"<!DOCTYPE html><html><head></head><body>
<div id="torrentinfo">
<table id="ett">
<tr><td>Posted</td><td>2026-10-02 06:30</td><td>Seeds</td><td>9</td></tr>
<tr><td>Uploader</td><td>someone</td><td>DLers</td><td>5</td></tr>
<tr><td>Size</td><td>42.13 MiB</td><td>Completes</td><td>12</td></tr>
</table>
<div id="etd"> A comment. </div>
<a href="https://exhentai.org/torrent/1/personal.torrent">Personalized Torrent</a>
<a href="https://exhentai.org/torrent/1/redistributable.torrent">Redistributable Torrent</a>
</div>
</body></html>"#;

const MY_TAGS_HTML: &str = r##"<!DOCTYPE html><html><head></head><body>
<script type="text/javascript">
var apiuid = 12345;
var apikey = "deadbeefcafe12345678";
</script>
<form id="tagset_form" action="" method="post">
	<div id="tagset_outer">
		<div><select onchange="change_tagset(this.value)"><option value="1" selected="selected">Tagset (1)</option></select></div>
		<div><input type="text" name="tagset_color" id="tagcolor" value="" /></div>
	</div>
</form>
<form id="usertag_form" action="" method="post">
	<div id="usertag_3437">
		<div><a href="https://exhentai.org/tag/language:chinese"><div id="tagpreview_3437" class="gt" title="language:chinese">chinese</div></a></div>
		<div><label class="lc"><input type="checkbox" id="tagwatch_3437" checked="checked" /><span></span> Watched</label></div>
		<div><label class="lc"><input type="checkbox" id="taghide_3437" /><span></span> Hidden</label></div>
		<div><input type="text" id="tagcolor_3437" class="tagcolor" value="#AABBCC" /></div>
		<div><input type="text" id="tagweight_3437" value="90" size="3" maxlength="3" /></div>
	</div>
</form>
</body></html>"##;

fn listing_html(rows: usize, with_search_banner: bool) -> Vec<u8> {
    let mut b = String::new();
    b.push_str(r#"<html><body><div class="ido"><div></div><div>"#);
    if with_search_banner {
        b.push_str(r#"<div class="searchtext"><p>Found 1000 results</p></div>"#);
    }
    b.push_str(r#"<table class="itg gltc"><tbody><tr><th></th><th>Published</th></tr>"#);
    for i in 0..rows {
        b.push_str(&format!(
            r#"<tr><td class="gl1c glcat"><div class="cn">Manga</div></td><td class="gl2c"><div class="glthumb"><img src="https://cdn.example/s{i}.jpg" /></div><div><div>2024-02-02</div></div><div class="ir" style="background-position:-48px -1px"></div><div>{pages} pages</div></td><td class="gl3c glname"><a href="https://exhentai.org/g/{gid}/stok{i:04}/"><div class="glink">Search {i}</div><div class="gt" title="tag:one">one</div></a></td><td class="gl4c"><div><a href="/uploader/su{i}">su{i}</a></div><div>{pages} pages</div></td></tr>"#,
            i = i,
            pages = i + 20,
            gid = 6000 + i,
        ));
    }
    b.push_str(r#"</tbody></table><a id="unext" href="https://exhentai.org/?next=2">Next &gt;</a></div></div></body></html>"#);
    b.into_bytes()
}

const NO_HITS_HTML: &str = r#"<html><body><div class="ido"><div><div class="searchtext"><p>Results</p></div></div><div><p>No unfiltered results found.</p></div></div></body></html>"#;

#[test]
fn get_gallery_and_by_id() {
    let paths = Arc::new(Mutex::new(Vec::<String>::new()));
    let paths_handler = paths.clone();
    let server = TestServer::start(move |req| {
        paths_handler.lock().unwrap().push(req.path.clone());
        if req.path == "/g/4421660/6c5fe50e63/" {
            TestResponse::html(detail_html())
        } else {
            TestResponse::status(404)
        }
    });
    let client = test_client(&server);
    let base = server.base_url.clone();

    let detail = client
        .get_gallery(&format!("{}/g/4421660/6c5fe50e63/", base))
        .expect("get gallery");
    assert_eq!(detail.gallery_id, 4421660);
    assert_eq!(detail.token, "6c5fe50e63");
    assert_eq!(detail.domain, format!("127.0.0.1:{}", server.port));
    assert_eq!(detail.title, "Test Gallery");
    assert_eq!(detail.length, 24);
    assert!(detail.rating > 0.0);
    assert_eq!(detail.torrent_count, 7);
    assert_eq!(detail.tags.len(), 1);

    let by_id = client
        .get_gallery_by_id(4421660, "6c5fe50e63")
        .expect("get gallery by id");
    assert_eq!(by_id.gallery_id, detail.gallery_id);
    assert_eq!(by_id.title, detail.title);

    client
        .get_gallery("/g/4421660/6c5fe50e63/")
        .expect("relative get gallery");
    assert_eq!(paths.lock().unwrap().len(), 3);

    let err = client
        .get_gallery(&format!("{}/not-a-gallery", base))
        .unwrap_err();
    assert!(err.is(ErrorKind::InvalidUrl));
    let err = client.get_gallery_by_id(0, "tok").unwrap_err();
    assert!(err.is(ErrorKind::InvalidArgument));
    let err = client.get_gallery_by_id(1, "../evil").unwrap_err();
    assert!(err.is(ErrorKind::InvalidArgument));
    let err = client
        .get_gallery(&format!("{}/g/1/tok/?api_key=TOPSECRET", base))
        .unwrap_err();
    assert!(err.is(ErrorKind::InvalidUrl));
    assert!(!err.to_string().contains("TOPSECRET"));
    let err = client
        .get_gallery(&format!("{}/g/1/tok/#frag", base))
        .unwrap_err();
    assert!(err.is(ErrorKind::InvalidUrl));
    let err = client
        .get_gallery("https://other.example/g/1/tok/")
        .unwrap_err();
    assert!(err.is(ErrorKind::InvalidUrl));
}

#[test]
fn gallery_pages_and_image() {
    let queries = Arc::new(Mutex::new(Vec::<String>::new()));
    let queries_handler = queries.clone();
    let server = TestServer::start(move |req| {
        queries_handler.lock().unwrap().push(req.query.clone());
        match req.path.as_str() {
            "/g/4421660/6c5fe50e63/" => TestResponse::html(pages_html(20)),
            "/s/c91e195f2d/4421660-1" => TestResponse::html(image_html()),
            _ => TestResponse::status(404),
        }
    });
    let client = test_client(&server);
    let base = server.base_url.clone();

    let pages = client
        .get_gallery_pages(&format!("{}/g/4421660/6c5fe50e63/?p=1", base))
        .expect("get gallery pages");
    assert_eq!(pages.total, 506);
    assert_eq!(pages.page_urls.len(), 20);
    assert_eq!(pages.thumbnails.len(), 20);
    assert_eq!(queries.lock().unwrap()[0], "p=1");
    assert!(pages.page_urls[0].contains("/s/"));
    assert!(!pages.thumbnails[0].sprite_url.is_empty());
    assert_eq!(pages.thumbnails[0].width, 200);
    assert_eq!(
        pages.gallery_url,
        format!("{}/g/4421660/6c5fe50e63/?p=1", base)
    );

    let image = client
        .get_image(&format!("{}/s/c91e195f2d/4421660-1", base))
        .expect("get image");
    assert_eq!(image.image_url, "https://cdn.example/full.jpg");
    assert_eq!(image.onclick, "return nl('SZF-483294')");
    assert!(image.nl_fallback_url.contains("nl="));
    assert!(image.nl_fallback_url.contains("SZF-483294"));

    client
        .get_image("/s/c91e195f2d/4421660-1")
        .expect("relative image url");
    let err = client.get_image(&format!("{}/g/1/tok/", base)).unwrap_err();
    assert!(err.is(ErrorKind::InvalidUrl));
}

#[test]
fn get_torrents() {
    let queries = Arc::new(Mutex::new(Vec::<HashMap<String, String>>::new()));
    let queries_handler = queries.clone();
    let server = TestServer::start(move |req| {
        if req.path != "/gallerytorrents.php" {
            return TestResponse::status(404);
        }
        queries_handler.lock().unwrap().push(req.query_map());
        TestResponse::html(torrents_html())
    });
    let client = test_client(&server);
    let base = server.base_url.clone();

    let torrents = client
        .get_torrents(&format!("{}/g/4421563/c8bd98b792/", base))
        .expect("get torrents");
    assert_eq!(torrents.len(), 2);
    for torrent in &torrents {
        assert!(!torrent.gtid.is_empty());
        assert!(!torrent.name.is_empty());
        assert!(!torrent.download_url.is_empty());
    }
    {
        let guard = queries.lock().unwrap();
        let q = &guard[0];
        assert_eq!(q.get("gid").map(|s| s.as_str()), Some("4421563"));
        assert_eq!(q.get("t").map(|s| s.as_str()), Some("c8bd98b792"));
    }

    client
        .get_torrents("/g/4421563/c8bd98b792/")
        .expect("relative get torrents");
    assert_eq!(queries.lock().unwrap().len(), 2);
}

#[test]
fn get_torrent_info_and_validation() {
    let requests = Arc::new(Mutex::new(Vec::<Request>::new()));
    let requests_handler = requests.clone();
    let server = TestServer::start(move |req| {
        requests_handler.lock().unwrap().push(req);
        TestResponse::html(TORRENT_INFO_HTML)
    });
    let mut cfg = test_config(&server);
    cfg.cookie = "ipb_member_id=12345; ipb_pass_hash=abcdef".to_string();
    let client = new_client(cfg).expect("client");
    let base = server.base_url.clone();

    let info = client
        .get_torrent_info(&format!("{}/g/4421563/c8bd98b792/", base), " 123 ")
        .expect("get torrent info");
    assert_eq!(info.info.posted, "2026-10-02 06:30");
    assert_eq!(info.info.seeds, 9);
    assert_eq!(info.info.uploader, "someone");
    assert_eq!(info.info.dlers, 5);
    assert_eq!(info.info.size, "42.13 MiB");
    assert_eq!(info.info.completes, 12);
    assert_eq!(info.info.comments, "A comment.");
    assert!(info.info.personalized);
    assert!(!info.personalized_url.is_empty());
    assert!(!info.redistributable_url.is_empty());

    {
        let reqs = requests.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        let req = &reqs[0];
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/gallerytorrents.php");
        let q = req.query_map();
        assert_eq!(q.get("gid").map(|s| s.as_str()), Some("4421563"));
        assert_eq!(q.get("t").map(|s| s.as_str()), Some("c8bd98b792"));
        let ct = req.header("content-type").unwrap_or("");
        assert!(ct.starts_with("application/x-www-form-urlencoded"));
        let form: HashMap<String, String> = url::form_urlencoded::parse(&req.body)
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        assert_eq!(form.get("gtid").map(|s| s.as_str()), Some("123"));
        assert_eq!(
            form.get("torrent_info").map(|s| s.as_str()),
            Some("Information")
        );
        assert_eq!(
            req.header("cookie"),
            Some("ipb_member_id=12345; ipb_pass_hash=abcdef; sl=dm_2")
        );
    }

    client
        .get_torrent_info("/g/4421563/c8bd98b792/", "123")
        .expect("relative get torrent info");
    assert_eq!(requests.lock().unwrap().len(), 2);

    // Validation failures never reach the network.
    let counter = Arc::new(AtomicUsize::new(0));
    let counter_handler = counter.clone();
    let server2 = TestServer::start(move |_req| {
        counter_handler.fetch_add(1, Ordering::SeqCst);
        TestResponse::html(TORRENT_INFO_HTML)
    });
    let client2 = test_client(&server2);
    let base2 = server2.base_url.clone();
    let err = client2
        .get_torrent_info(&format!("{}/not-a-gallery", base2), "123")
        .unwrap_err();
    assert!(err.is(ErrorKind::InvalidUrl));
    let long_gtid = "1".repeat(65);
    for gtid in ["", "   ", "abc/def", "abc def", long_gtid.as_str()] {
        let err = client2
            .get_torrent_info(&format!("{}/g/1/tok/", base2), gtid)
            .unwrap_err();
        assert!(err.is(ErrorKind::InvalidArgument), "gtid={gtid:?}");
    }
    assert_eq!(counter.load(Ordering::SeqCst), 0);
}

#[test]
fn torrent_info_retries_form_post() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let bodies = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let attempts_handler = attempts.clone();
    let bodies_handler = bodies.clone();
    let server = TestServer::start(move |req| {
        bodies_handler.lock().unwrap().push(req.body.clone());
        let n = attempts_handler.fetch_add(1, Ordering::SeqCst) + 1;
        if n == 1 {
            TestResponse::status(503)
        } else {
            TestResponse::html(TORRENT_INFO_HTML)
        }
    });
    let mut cfg = test_config(&server);
    cfg.max_retries = 1;
    cfg.retry_delay = Duration::from_millis(1);
    let client = new_client(cfg).expect("client");
    let info = client
        .get_torrent_info(&format!("{}/g/1/tok/", server.base_url), "123")
        .expect("torrent info after retry");
    assert_eq!(info.info.seeds, 9);
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    for body in bodies.lock().unwrap().iter() {
        let form: HashMap<String, String> = url::form_urlencoded::parse(body)
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        assert_eq!(form.get("gtid").map(|s| s.as_str()), Some("123"));
        assert_eq!(
            form.get("torrent_info").map(|s| s.as_str()),
            Some("Information")
        );
    }
}

#[test]
fn torrent_info_errors() {
    type ErrorCheck = fn(&Error) -> bool;
    let cases: Vec<(&str, u16, &str, ErrorCheck)> = vec![
        ("permission denied", 403, "forbidden", |err| {
            err.is(ErrorKind::PermissionDenied)
                && err.status_code() == Some(403)
                && err.is(ErrorKind::HttpStatus)
        }),
        (
            "sad panda",
            200,
            "<html><head></head><body></body></html>",
            |err| err.is(ErrorKind::SessionExpired),
        ),
        (
            "ip banned",
            200,
            "<html><body>This IP address has been temporarily banned</body></html>",
            |err| err.is(ErrorKind::IpBanned),
        ),
        (
            "unexpected page",
            200,
            "<html><body>hello world</body></html>",
            |err| err.is(ErrorKind::UnexpectedPage),
        ),
        ("empty response", 200, "", |err| {
            err.is(ErrorKind::SessionExpired)
        }),
    ];
    for (name, status, body, check) in cases {
        let server = TestServer::start(move |_req| {
            let mut resp = TestResponse::status(status);
            if status == 200 {
                resp = TestResponse::html(body);
            }
            resp
        });
        let client = test_client(&server);
        let err = client
            .get_torrent_info(&format!("{}/g/1/tok/", server.base_url), "123")
            .unwrap_err();
        assert!(check(&err), "case {name}: err={err:?}");
    }
}

#[test]
fn auth_states_and_mytags() {
    // Authenticated from a real page without auth cookies.
    let cookie_seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let cookie_handler = cookie_seen.clone();
    let server = TestServer::start(move |req| {
        if req.path != "/mytags" {
            return TestResponse::status(404);
        }
        cookie_handler
            .lock()
            .unwrap()
            .push(req.header("cookie").unwrap_or("").to_string());
        TestResponse::html(MY_TAGS_HTML)
    });
    let client = test_client(&server);
    let status = client.check_auth().expect("check auth");
    assert!(status.authenticated);
    assert_eq!(status.state, AuthState::Authenticated);
    assert_eq!(status.status_code, Some(200));
    assert_eq!(status.site, Site::ExHentai);
    assert!(client.is_authenticated().unwrap());
    let snapshot = client.get_my_tags().expect("get my tags");
    assert_eq!(snapshot.tags.len(), 1);
    assert_eq!(snapshot.api_uid, 12345);
    assert!(!snapshot.api_key.is_empty());
    let json = serde_json::to_string(&snapshot).unwrap();
    assert!(!json.contains(&snapshot.api_key));
    assert!(!json.contains("api_key"));
    assert!(!json.contains("api_uid"));
    for cookie in cookie_seen.lock().unwrap().iter() {
        assert_eq!(cookie, "sl=dm_2");
    }

    // Login page returned, even with a cookie configured.
    let login_html = r#"<html><body><form method="post"><input type="text" name="UserName"/><input type="password" name="PassWord"/></form></body></html>"#;
    let server = TestServer::start(move |_req| TestResponse::html(login_html));
    let mut cfg = test_config(&server);
    cfg.cookie = "ipb_member_id=1; ipb_pass_hash=x; igneous=y; sk=z".to_string();
    let client = new_client(cfg).expect("client");
    let status = client.check_auth().expect("check auth login page");
    assert!(!status.authenticated);
    assert_eq!(status.state, AuthState::NotLoggedIn);
    let err = client.get_my_tags().unwrap_err();
    assert!(err.is(ErrorKind::NotAuthenticated));

    // Empty body: sad panda / rejected session.
    let server = TestServer::start(move |_req| TestResponse::status(200));
    let client = test_client(&server);
    let status = client.check_auth().expect("check auth empty");
    assert!(!status.authenticated);
    assert_eq!(status.state, AuthState::SessionExpired);
    let err = client.get_my_tags().unwrap_err();
    assert!(err.is(ErrorKind::NotAuthenticated));
    assert!(err.is(ErrorKind::SessionExpired));

    // Temporary IP ban.
    let server = TestServer::start(move |_req| {
        TestResponse::html("<html><body>This IP address has been temporarily banned</body></html>")
    });
    let client = test_client(&server);
    let status = client.check_auth().expect("check auth banned");
    assert!(!status.authenticated);
    assert_eq!(status.state, AuthState::IpBanned);
    let err = client
        .get_gallery(&format!("{}/g/1/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::IpBanned));

    // Challenge page.
    let server = TestServer::start(move |_req| {
        TestResponse::html("<html><body>Just a moment...</body></html>")
    });
    let client = test_client(&server);
    let status = client.check_auth().expect("check auth challenge");
    assert!(!status.authenticated);
    assert_eq!(status.state, AuthState::AccessBlocked);

    // HTTP status based auth states.
    for (code, expected) in [
        (401u16, AuthState::NotLoggedIn),
        (403, AuthState::PermissionDenied),
        (429, AuthState::RateLimited),
        (503, AuthState::RateLimited),
    ] {
        let server = TestServer::start(move |_req| TestResponse::status(code));
        let client = test_client(&server);
        let status = client.check_auth().expect("check auth status");
        assert!(!status.authenticated);
        assert_eq!(status.state, expected, "code={code}");
        assert_eq!(status.status_code, Some(code));
    }

    // A page with markers but no credentials is unknown auth state.
    let server = TestServer::start(move |_req| {
        TestResponse::html(r#"<html><body><form id="usertag_form"></form></body></html>"#)
    });
    let client = test_client(&server);
    let status = client.check_auth().expect("check auth unknown");
    assert!(!status.authenticated);
    assert_eq!(status.state, AuthState::Unknown);
}

#[test]
fn cookies_and_config_validation() {
    let got_cookie = Arc::new(Mutex::new(Vec::<String>::new()));
    let got_cookie_handler = got_cookie.clone();
    let server = TestServer::start(move |req| {
        got_cookie_handler
            .lock()
            .unwrap()
            .push(req.header("cookie").unwrap_or("").to_string());
        TestResponse::html(detail_html())
    });
    let mut cfg = test_config(&server);
    cfg.cookie = "ipb_member_id=123; ipb_pass_hash=pass456; igneous=ig789; sk=skabc".to_string();
    let client = new_client(cfg).expect("client");
    client
        .get_gallery(&format!("{}/g/4421660/6c5fe50e63/", server.base_url))
        .expect("get gallery");
    {
        let cookies = got_cookie.lock().unwrap();
        let header = &cookies[0];
        for part in [
            "ipb_member_id=123",
            "ipb_pass_hash=pass456",
            "igneous=ig789",
            "sk=skabc",
        ] {
            assert!(header.contains(part), "cookie header = {header:?}");
        }
    }

    // External cookie jar.
    let jar = CookieJar::new();
    jar.set("ipb_member_id", "42");
    let mut cfg = test_config(&server);
    cfg.cookie_jar = Some(jar);
    let client = new_client(cfg).expect("client with jar");
    client
        .get_gallery(&format!("{}/g/4421660/6c5fe50e63/", server.base_url))
        .expect("get gallery with jar");
    assert!(got_cookie.lock().unwrap()[1].contains("ipb_member_id=42"));

    for raw in ["not-a-pair", "a=1\nb=2", " ; ; "] {
        let cfg = Config {
            cookie: raw.to_string(),
            ..Config::default()
        };
        let err = new_client(cfg).expect_err("invalid cookie");
        assert!(err.is(ErrorKind::InvalidConfig), "cookie={raw:?}");
    }

    let invalid_configs = vec![
        Config {
            base_url: Some(Url::parse("ftp://exhentai.org").unwrap()),
            ..Config::default()
        },
        Config {
            base_url: Some(Url::parse("https://user:pass@exhentai.org").unwrap()),
            ..Config::default()
        },
        Config {
            base_url: Some(Url::parse("https://exhentai.org/some/path").unwrap()),
            ..Config::default()
        },
        Config {
            base_url: Some(Url::parse("https://exhentai.org/?x=1").unwrap()),
            ..Config::default()
        },
        Config {
            max_response_bytes: 0,
            ..Config::default()
        },
        Config {
            max_retries: 100,
            ..Config::default()
        },
        Config {
            proxy: Some(Url::parse("ftp://proxy.example").unwrap()),
            ..Config::default()
        },
    ];
    for (i, cfg) in invalid_configs.into_iter().enumerate() {
        let err = new_client(cfg).expect_err("invalid config");
        assert!(err.is(ErrorKind::InvalidConfig), "config[{i}]");
    }

    // Negative retries disable retries and are valid.
    let cfg = Config {
        max_retries: -1,
        request_interval: Duration::ZERO,
        ..Config::default()
    };
    assert!(new_client(cfg).is_ok());

    let zero = new_client(Config::default()).expect("default client");
    assert_eq!(zero.site(), Site::EHentai);
    assert_eq!(zero.base_url().host_str(), Some("e-hentai.org"));
    assert_eq!(zero.base_url().as_str(), "https://e-hentai.org/");
}

#[test]
fn retries_and_statuses() {
    // 503 retried then succeeds.
    let count = Arc::new(AtomicUsize::new(0));
    let count_handler = count.clone();
    let server = TestServer::start(move |req| {
        assert_eq!(req.method, "GET");
        let n = count_handler.fetch_add(1, Ordering::SeqCst) + 1;
        if n < 3 {
            TestResponse::status(503)
        } else {
            TestResponse::html(detail_html())
        }
    });
    let mut cfg = test_config(&server);
    cfg.max_retries = 2;
    let client = new_client(cfg).expect("client");
    client
        .get_gallery(&format!("{}/g/4421660/6c5fe50e63/", server.base_url))
        .expect("gallery after retries");
    assert_eq!(count.load(Ordering::SeqCst), 3);

    // 404 is not retried.
    let count = Arc::new(AtomicUsize::new(0));
    let count_handler = count.clone();
    let server = TestServer::start(move |_req| {
        count_handler.fetch_add(1, Ordering::SeqCst);
        TestResponse::status(404)
    });
    let mut cfg = test_config(&server);
    cfg.max_retries = 2;
    let client = new_client(cfg).expect("client");
    let err = client
        .get_gallery(&format!("{}/g/1/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::HttpStatus));
    assert_eq!(err.status_code(), Some(404));
    assert_eq!(count.load(Ordering::SeqCst), 1);

    // 401 and 403 classification and no retry.
    for (code, want) in [
        (401u16, ErrorKind::NotAuthenticated),
        (403, ErrorKind::PermissionDenied),
    ] {
        let count = Arc::new(AtomicUsize::new(0));
        let count_handler = count.clone();
        let server = TestServer::start(move |_req| {
            count_handler.fetch_add(1, Ordering::SeqCst);
            TestResponse::status(code)
        });
        let mut cfg = test_config(&server);
        cfg.max_retries = 2;
        let client = new_client(cfg).expect("client");
        let err = client
            .get_gallery(&format!("{}/g/1/tok/", server.base_url))
            .unwrap_err();
        assert!(err.is(want), "code={code}: {err:?}");
        assert_eq!(err.status_code(), Some(code));
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    // Retry-After: 0 then succeeds.
    let count = Arc::new(AtomicUsize::new(0));
    let count_handler = count.clone();
    let server = TestServer::start(move |_req| {
        let n = count_handler.fetch_add(1, Ordering::SeqCst) + 1;
        if n == 1 {
            TestResponse::status(503).with_header("Retry-After", "0")
        } else {
            TestResponse::html(detail_html())
        }
    });
    let mut cfg = test_config(&server);
    cfg.max_retries = 1;
    let client = new_client(cfg).expect("client");
    client
        .get_gallery(&format!("{}/g/4421660/6c5fe50e63/", server.base_url))
        .expect("gallery after Retry-After");
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[test]
fn timeouts_redirects_limits_and_rate_limit() {
    // Per-attempt timeout is not retried.
    let count = Arc::new(AtomicUsize::new(0));
    let count_handler = count.clone();
    let server = TestServer::start(move |_req| {
        count_handler.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(150));
        TestResponse::html(detail_html())
    });
    let mut cfg = test_config(&server);
    cfg.timeout = Duration::from_millis(30);
    cfg.max_retries = 2;
    let client = new_client(cfg).expect("client");
    let start = Instant::now();
    let err = client
        .get_gallery(&format!("{}/g/1/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::Timeout), "err = {err:?}");
    assert!(start.elapsed() < Duration::from_millis(500));
    assert_eq!(count.load(Ordering::SeqCst), 1);

    // Same-origin redirect is allowed.
    let paths = Arc::new(Mutex::new(Vec::<String>::new()));
    let paths_handler = paths.clone();
    let server = TestServer::start(move |req| {
        paths_handler.lock().unwrap().push(req.path.clone());
        match req.path.as_str() {
            "/g/1/aaa/" => TestResponse::redirect("/g/1/bbb/"),
            "/g/1/bbb/" => TestResponse::html(detail_html()),
            _ => TestResponse::status(404),
        }
    });
    let client = test_client(&server);
    client
        .get_gallery(&format!("{}/g/1/aaa/", server.base_url))
        .expect("same-origin redirect");
    assert_eq!(
        *paths.lock().unwrap(),
        vec!["/g/1/aaa/".to_string(), "/g/1/bbb/".to_string()]
    );

    // Cross-origin redirect is rejected without retry.
    let count = Arc::new(AtomicUsize::new(0));
    let count_handler = count.clone();
    let server = TestServer::start(move |_req| {
        count_handler.fetch_add(1, Ordering::SeqCst);
        TestResponse::redirect("http://evil.example/g/1/bbb/")
    });
    let mut cfg = test_config(&server);
    cfg.max_retries = 2;
    let client = new_client(cfg).expect("client");
    let err = client
        .get_gallery(&format!("{}/g/1/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::CrossOriginRedirect), "err = {err:?}");
    assert_eq!(count.load(Ordering::SeqCst), 1);

    // Too many redirects.
    let count = Arc::new(AtomicUsize::new(0));
    let count_handler = count.clone();
    let server = TestServer::start(move |_req| {
        count_handler.fetch_add(1, Ordering::SeqCst);
        TestResponse::redirect("/g/1/tok/")
    });
    let mut cfg = test_config(&server);
    cfg.max_retries = 2;
    let client = new_client(cfg).expect("client");
    let err = client
        .get_gallery(&format!("{}/g/1/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::TooManyRedirects), "err = {err:?}");
    let hops = count.load(Ordering::SeqCst);
    assert!((1..=6).contains(&hops), "redirect attempts = {hops}");

    // Custom CheckRedirect runs after safety checks.
    let called = Arc::new(AtomicUsize::new(0));
    let called_handler = called.clone();
    let server = TestServer::start(move |_req| TestResponse::redirect("http://evil.example/x"));
    let mut cfg = test_config(&server);
    cfg.check_redirect = Some(Arc::new(move |_target, _previous| {
        called_handler.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }));
    let client = new_client(cfg).expect("client");
    let err = client
        .get_gallery(&format!("{}/g/1/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::CrossOriginRedirect));
    assert_eq!(called.load(Ordering::SeqCst), 0);

    // Response size limit.
    let server = TestServer::start(move |_req| TestResponse::html("a".repeat(1024)));
    let mut cfg = test_config(&server);
    cfg.max_response_bytes = 64;
    let client = new_client(cfg).expect("client");
    let err = client
        .get_gallery(&format!("{}/g/1/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::ResponseTooLarge));
    assert_eq!(err.kind(), ErrorKind::ResponseTooLarge);

    // Request spacing.
    let times = Arc::new(Mutex::new(Vec::<Instant>::new()));
    let times_handler = times.clone();
    let server = TestServer::start(move |_req| {
        times_handler.lock().unwrap().push(Instant::now());
        TestResponse::html(MY_TAGS_HTML)
    });
    let mut cfg = test_config(&server);
    cfg.request_interval = Duration::from_millis(30);
    let client = new_client(cfg).expect("client");
    client.check_auth().expect("check auth");
    client.get_my_tags().expect("get my tags");
    let recorded = times.lock().unwrap();
    assert_eq!(recorded.len(), 2);
    let gap = recorded[1].duration_since(recorded[0]);
    assert!(gap >= Duration::from_millis(20), "gap = {gap:?}");
}

#[test]
fn proxy_routes_requests() {
    let raw_targets = Arc::new(Mutex::new(Vec::<String>::new()));
    let raw_targets_handler = raw_targets.clone();
    let proxy = TestServer::start(move |req| {
        raw_targets_handler
            .lock()
            .unwrap()
            .push(req.raw_target.clone());
        TestResponse::html(image_html())
    });
    let cfg = Config {
        site: Site::ExHentai,
        base_url: Some(Url::parse("http://example.invalid").unwrap()),
        proxy: Some(Url::parse(&proxy.base_url).unwrap()),
        request_interval: Duration::ZERO,
        max_retries: 0,
        timeout: Duration::from_secs(5),
        user_agent: "test-agent/1.0".to_string(),
        ..Config::default()
    };
    let client = new_client(cfg).expect("proxy client");
    let image = client
        .get_image("http://example.invalid/s/abc/123-1")
        .expect("get image through proxy");
    assert_eq!(image.image_url, "https://cdn.example/full.jpg");
    let targets = raw_targets.lock().unwrap();
    assert_eq!(targets.len(), 1);
    assert!(
        targets[0].starts_with("http://example.invalid/s/abc/123-1"),
        "proxy target = {:?}",
        targets[0]
    );
}

#[test]
fn search_listing_and_pagination() {
    let requests = Arc::new(Mutex::new(Vec::<Request>::new()));
    let requests_handler = requests.clone();
    let server = TestServer::start(move |req| {
        requests_handler.lock().unwrap().push(req.clone());
        let q = req.query_map();
        if q.get("page").map(|s| s.as_str()) == Some("next-search") {
            return TestResponse::html(listing_html(2, true));
        }
        if q.get("page").map(|s| s.as_str()) == Some("next-listing") {
            return TestResponse::html(listing_html(2, false));
        }
        if q.contains_key("f_search") {
            return TestResponse::html(listing_html(2, true));
        }
        if q.contains_key("no-hits") || req.path == "/nohits" {
            return TestResponse::html(NO_HITS_HTML);
        }
        if q.contains_key("unexpected") {
            return TestResponse::html("<html><body><p>hello</p></body></html>");
        }
        TestResponse::html(listing_html(2, false))
    });
    let client = test_client(&server);
    let base = server.base_url.clone();

    let opts = SearchOptions {
        keyword: "yuri".to_string(),
        categories: vec!["manga".to_string()],
        tags: vec!["female:yuri".to_string()],
        min_pages: Some(5),
        has_torrent: true,
        ..SearchOptions::default()
    };
    let page = client.search(Some(&opts)).expect("search");
    assert!(page.results_found);
    assert_eq!(page.results.len(), 2);
    assert!(page.search_total_ok);
    assert_eq!(page.search_total, 1000);
    assert_eq!(page.next_url, "https://exhentai.org/?next=2");
    {
        let reqs = requests.lock().unwrap();
        let q = reqs.last().unwrap().query_map();
        let f_search = q.get("f_search").cloned().unwrap_or_default();
        assert!(f_search.contains("yuri"), "f_search = {f_search}");
        assert!(
            f_search.contains("tag:female:yuri"),
            "f_search = {f_search}"
        );
        assert!(q.contains_key("f_cats"));
        assert_eq!(q.get("advsearch").map(|s| s.as_str()), Some("1"));
        assert_eq!(q.get("f_spf").map(|s| s.as_str()), Some("5"));
        assert_eq!(q.get("f_sto").map(|s| s.as_str()), Some("on"));
    }

    client
        .get_search_page(&format!("{}/?page=next-search", base))
        .expect("get search page");
    assert_eq!(
        requests
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .query_map()
            .get("page")
            .map(|s| s.as_str()),
        Some("next-search")
    );

    let listing = client.get_gallery_listing(None).expect("listing");
    assert!(listing.results_found);
    assert_eq!(listing.results.len(), 2);
    assert_eq!(requests.lock().unwrap().last().unwrap().query, "");

    let listing_opts = ListingOptions {
        categories: vec!["manga".to_string()],
        nav: ListingNavOptions {
            seek: "2024-01".to_string(),
            jump: "1y".to_string(),
        },
    };
    client
        .get_gallery_listing(Some(&listing_opts))
        .expect("filtered listing");
    {
        let reqs = requests.lock().unwrap();
        let q = reqs.last().unwrap().query_map();
        assert!(q.contains_key("f_cats"));
        assert_eq!(q.get("seek").map(|s| s.as_str()), Some("2024-01"));
        assert_eq!(q.get("jump").map(|s| s.as_str()), Some("1y"));
    }

    client
        .get_listing_page(&format!("{}/?page=next-listing", base))
        .expect("get listing page");
    assert_eq!(
        requests
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .query_map()
            .get("page")
            .map(|s| s.as_str()),
        Some("next-listing")
    );

    let no_hits = client
        .get_search_page(&format!("{}/nohits", base))
        .expect("no hits search");
    assert!(!no_hits.results_found);
    assert!(no_hits.no_hits.contains("No unfiltered"));

    let err = client
        .get_search_page(&format!("{}/?unexpected=1", base))
        .unwrap_err();
    assert!(err.is(ErrorKind::UnexpectedPage), "err = {err:?}");
}

#[test]
fn secret_hygiene_and_sanitize_url() {
    let server = TestServer::start(move |_req| TestResponse::status(500));
    let mut cfg = test_config(&server);
    cfg.cookie =
        "ipb_member_id=123; ipb_pass_hash=pass456; igneous=ig789; sk=skabc; note=SUPERSECRETCOOKIE"
            .to_string();
    let client = new_client(cfg).expect("client");
    let err = client
        .get_gallery(&format!("{}/g/4421660/6c5fe50e63/", server.base_url))
        .unwrap_err();
    let text = err.to_string();
    for secret in ["SUPERSECRETCOOKIE", "ig789", "skabc", "pass456"] {
        assert!(!text.contains(secret), "error leaked {secret}: {text}");
    }
    assert!(text.contains("/g/4421660/6c5fe50e63/"), "error = {text}");
    assert_eq!(err.status_code(), Some(500));

    let sanitized = sanitize_url(
        "https://user:USERPASSWORD@exhentai.org/path?api_key=KEYVALUE&f_search=cat&sk=SKVALUE",
    );
    assert!(!sanitized.contains("USERPASSWORD"));
    assert!(!sanitized.contains("KEYVALUE"));
    assert!(!sanitized.contains("SKVALUE"));
    assert!(sanitized.contains("REDACTED"));
    assert!(sanitized.contains("f_search=cat"));
    assert_eq!(sanitize_url("://bad"), "<invalid URL>");
    let sanitized =
        sanitize_url("https://exhentai.org/path?IPB_MEMBER_ID=1&igneous=2&csrf_token=3");
    assert!(!sanitized.contains("=1"));
    assert!(!sanitized.contains("=2"));
    assert!(!sanitized.contains("=3"));
}

#[test]
fn unreachable_network_error_is_typed() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let cfg = Config {
        site: Site::ExHentai,
        base_url: Some(Url::parse(&format!("http://127.0.0.1:{}", port)).unwrap()),
        request_interval: Duration::ZERO,
        max_retries: 1,
        retry_delay: Duration::from_millis(1),
        timeout: Duration::from_millis(500),
        ..Config::default()
    };
    let client = new_client(cfg).expect("client");
    let err = client.get_gallery("/g/1/tok/").unwrap_err();
    assert!(
        err.is(ErrorKind::Network) || err.is(ErrorKind::Timeout),
        "err = {err:?}"
    );
}

#[test]
fn gallery_pages_and_image_error_paths() {
    let server = TestServer::start(move |req| match req.path.as_str() {
        "/g/1/tok/" => TestResponse::html("<html><body>hello world</body></html>"),
        "/s/a/1-1" => TestResponse::html("<html><body>hello world</body></html>"),
        _ => TestResponse::html("<html><head></head><body></body></html>"),
    });
    let client = test_client(&server);
    let err = client
        .get_gallery_pages(&format!("{}/g/1/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::UnexpectedPage));
    let err = client
        .get_image(&format!("{}/s/a/1-1", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::UnexpectedPage));
    let err = client
        .get_gallery_pages(&format!("{}/g/2/tok/", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::SessionExpired));
    assert!(err.is(ErrorKind::NotAuthenticated));
    let err = client
        .get_image(&format!("{}/s/a/2-1", server.base_url))
        .unwrap_err();
    assert!(err.is(ErrorKind::SessionExpired));
}
