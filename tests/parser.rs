use e_hentai_parser::htmlscan::{Scanner, TokenType};
use e_hentai_parser::*;

fn details_html(tags: usize) -> String {
    let mut b = String::new();
    b.push_str(r#"<html><body>"#);
    b.push_str(
        r#"<div id="gd1"><div style="background:url(https://cdn.example/cover.jpg) -0px -0px no-repeat"></div></div>"#,
    );
    b.push_str(r#"<div id="gn">Test Gallery</div><div id="gj">テスト</div>"#);
    b.push_str(r#"<div id="gdc"><div>Doujinshi</div></div>"#);
    b.push_str(r#"<div id="gdn"><a href="/uploader">uploader</a></div>"#);
    b.push_str(r#"<div id="gdd"><table><tbody>"#);
    for cell in [
        "2024-01-02 03:04",
        "123456",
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
    b.push_str(r#"<div id="taglist"><table><tbody><tr><td>artist:</td><td>"#);
    for i in 0..tags {
        b.push_str(&format!(r#"<div><a href="/tag/{}">tag-{}</a></div>"#, i, i));
    }
    b.push_str(r#"</td></tr></tbody></table></div>"#);
    b.push_str(
        r##"<div id="gd5"><p><a href="#" onclick="return popUp('https://e-hentai.org/gallerytorrents.php?gid=1',610,590)">Torrent Download (7)</a></p></div>"##,
    );
    b.push_str(r#"</body></html>"#);
    b
}

fn compact_listing_html(rows: usize) -> Vec<u8> {
    let mut b = String::new();
    b.push_str(r#"<html><body><div class="ido"><div></div><div>"#);
    b.push_str(
        r#"<table class="itg gltc"><tbody><tr><th></th><th>Published</th><th>Title</th></tr>"#,
    );
    for i in 0..rows {
        b.push_str(&format!(
            r#"<tr>
<td class="gl1c glcat"><div class="cn ct2">Doujinshi</div></td>
<td class="gl2c"><div class="glthumb"><div><img src="https://cdn.example/thumb{i}.jpg" /></div><div><div><div class="cn ct2">Doujinshi</div><div>2024-01-01</div></div><div><div class="ir" style="background-position:-32px -1px;opacity:1"></div><div>{pages} pages</div></div></div></div><div><div>2024-01-01</div><div class="ir" style="background-position:-32px -1px"></div></div></td>
<td class="gl3c glname"><a href="https://exhentai.org/g/{gid}/tok{i:04}/"><div class="glink">Gallery {i}</div><div><div class="gt" title="female:yuri">yuri</div></div></a></td>
<td class="gl4c glhide"><div><a href="https://exhentai.org/uploader/u{i}">user{i}</a></div><div>{pages} pages</div></td>
</tr>"#,
            i = i,
            pages = i + 10,
            gid = 3000 + i,
        ));
    }
    b.push_str(r#"</tbody></table><div class="searchnav"><div><a id="dnext" href="https://exhentai.org/?next=9999">Next &gt;</a></div></div></div></div>"#);
    b.push_str(r#"<script>var prevurl="https://exhentai.org/?prev=1";var nexturl="https://exhentai.org/?next=2";var mindate="2007-03-20";var maxdate="2026-10-01";var rangemin=74;var rangemax=80;var rangespan=2;</script>"#);
    b.push_str(r#"</body></html>"#);
    b.into_bytes()
}

fn thumbnail_listing_html(rows: usize) -> Vec<u8> {
    let mut b = String::new();
    b.push_str(r#"<html><body><table class="itg gltm"><tbody>"#);
    for i in 0..rows {
        b.push_str(&format!(
            r#"<tr>
<td class="gl3m glname"><a href="https://exhentai.org/g/{gid}/tok{i:04}/"><div class="glink">Gallery {i}</div></a></td>
<td class="gl1m"><div class="cs">Doujinshi</div></td>
<td class="gl2m"><div class="glthumb"><img data-src="https://cdn.example/t{i}.jpg" /></div><div class="ir" style="background-position:-16px -1px"></div><div>2024-01-01</div><div>{pages} pages</div></td>
<td class="gl5m"><div><a href="/uploader/u{i}">user{i}</a></div><div>{pages} pages</div></td>
</tr>"#,
            i = i,
            pages = i + 10,
            gid = 4000 + i,
        ));
    }
    b.push_str(r#"</tbody></table></body></html>"#);
    b.into_bytes()
}

fn extended_listing_html(rows: usize) -> Vec<u8> {
    let mut b = String::new();
    b.push_str(r#"<html><body><table class="itg glte"><tbody>"#);
    for i in 0..rows {
        b.push_str(&format!(
            r#"<tr>
<td class="gl1e"><img src="https://cdn.example/e{i}.jpg" /></td>
<td class="gl2e"><div class="gl3e"><div class="cn">Doujinshi</div><div>2024-01-01</div><div class="ir" style="background-position:-16px -1px"></div><div>{pages} pages</div><div><a href="https://exhentai.org/uploader/u{i}">user{i}</a></div></div>
<div class="gl4e glname"><div class="glink">Gallery {i}</div><table><tr><td><div title="female:yuri">yuri</div></td><td><div title="language:english">english</div></td></tr></table></div>
<a href="https://exhentai.org/g/{gid}/tok{i:04}/">open</a></td>
</tr>"#,
            i = i,
            pages = i + 10,
            gid = 5000 + i,
        ));
    }
    b.push_str(r#"</tbody></table></body></html>"#);
    b.into_bytes()
}

fn search_html(rows: usize) -> Vec<u8> {
    let mut b = String::new();
    b.push_str(r#"<html><body><div class="ido"><div></div><div><div class="searchtext"><p>Found 1000 results</p></div>"#);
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

const MY_TAGS_FIXTURE: &str = r##"<!DOCTYPE html><html><head></head><body>
<script type="text/javascript">
var apiuid = 12345;
var apikey = "deadbeefcafe12345678";
</script>
<form id="tagset_form" action="" method="post">
	<div id="tagset_outer">
		<div><input type="text" name="tagset_name" id="tagset_name" value="Tagset" /></div>
		<div><select onchange="change_tagset(this.value)"><option value="1" selected="selected">Tagset (3)</option></select></div>
		<div><input type="text" name="tagset_color" id="tagcolor" value="" placeholder="#default" size="7" maxlength="7" /></div>
	</div>
</form>
<form id="usertag_form" action="" method="post">
	<input type="hidden" id="usertag_action" name="usertag_action" value="" />
	<div id="usertag_0">
		<div><input type="text" id="tagname_0" name="tagname_new" /></div>
		<div><label class="lc"><input type="checkbox" id="tagwatch_0" name="tagwatch_new" /><span></span> Watched</label></div>
		<div><label class="lc"><input type="checkbox" id="taghide_0" name="taghide_new" /><span></span> Hidden</label></div>
		<div><input type="text" id="tagcolor_0" name="tagcolor_new" class="tagcolor" value="" /></div>
		<div><input type="text" id="tagweight_0" name="tagweight_new" value="10" size="3" maxlength="3" /></div>
	</div>
	<div id="usertag_3437">
		<div><a href="https://exhentai.org/tag/language:chinese"><div id="tagpreview_3437" class="gt" title="language:chinese">chinese</div></a></div>
		<div><label class="lc"><input type="checkbox" id="tagwatch_3437" checked="checked" /><span></span> Watched</label></div>
		<div><label class="lc"><input type="checkbox" id="taghide_3437" /><span></span> Hidden</label></div>
		<div><input type="text" id="tagcolor_3437" class="tagcolor" value="" /></div>
		<div><input type="text" id="tagweight_3437" value="90" size="3" maxlength="3" /></div>
	</div>
	<div id="usertag_304301">
		<div><a href="https://exhentai.org/tag/male:males+only"><div id="tagpreview_304301" class="gt" title="male:males only">m:males only</div></a></div>
		<div><label class="lc"><input type="checkbox" id="tagwatch_304301" /><span></span> Watched</label></div>
		<div><label class="lc"><input type="checkbox" id="taghide_304301" checked="checked" /><span></span> Hidden</label></div>
		<div><input type="text" id="tagcolor_304301" class="tagcolor" value="" /></div>
		<div><input type="text" id="tagweight_304301" value="-10" size="3" maxlength="3" /></div>
	</div>
	<div id="usertag_5354">
		<div><a href="https://exhentai.org/tag/male:gender+change"><div id="tagpreview_5354" class="gt" title="male:gender change">m:gender change</div></a></div>
		<div><label class="lc"><input type="checkbox" id="tagwatch_5354" checked="checked" /><span></span> Watched</label></div>
		<div><label class="lc"><input type="checkbox" id="taghide_5354" /><span></span> Hidden</label></div>
		<div><input type="text" id="tagcolor_5354" class="tagcolor" value="#AABBCC" /></div>
		<div><input type="text" id="tagweight_5354" value="6" size="3" maxlength="3" /></div>
	</div>
</form>
</body></html>"##;

#[test]
fn parse_stars_cases() {
    let cases = [
        ("background-position:0px -1px;opacity:1", 5.0),
        ("background-position:0px -21px;opacity:1", 4.5),
        ("background-position:-16px -1px;opacity:1", 4.0),
        ("background-position:-16px -21px;opacity:1", 3.5),
        ("background-position:-32px -1px;opacity:1", 3.0),
        ("background-position:-32px -21px;opacity:1", 2.5),
        ("background-position:-48px -1px;opacity:1", 2.0),
        ("background-position:-48px -21px;opacity:1", 1.5),
        ("background-position:-64px -1px;opacity:1", 1.0),
        ("background-position:-64px -21px;opacity:1", 0.5),
        ("background-position:-80px -1px;opacity:1", 0.0),
        ("", 0.0),
        ("no-match-here", 0.0),
    ];
    for (input, expect) in cases {
        assert_eq!(parse_stars(input), expect, "input={input:?}");
    }
}

#[test]
fn build_category_filter_cases() {
    assert_eq!(build_category_filter::<&str>(&[]), "");
    assert_eq!(
        build_category_filter(&["doujinshi"]),
        format!("{}", 1023 ^ 2)
    );
    assert_eq!(build_category_filter(&["manga"]), format!("{}", 1023 ^ 4));
    assert_eq!(
        build_category_filter(&["doujinshi", "manga"]),
        format!("{}", 1023 ^ 6)
    );
    assert_eq!(
        build_category_filter(&[
            "doujinshi",
            "manga",
            "artistcg",
            "gamecg",
            "imageset",
            "cosplay",
            "asianporn",
            "nonh",
            "western",
            "misc",
        ]),
        "0"
    );
    assert_eq!(build_category_filter(&["unknown"]), "");
}

#[test]
fn parse_gallery_url_cases() {
    let cases = [
        (
            "https://exhentai.org/g/123456/abcdef1234/",
            ("exhentai.org", "123456", "abcdef1234"),
        ),
        (
            "https://e-hentai.org/g/123456/abcdef1234/",
            ("e-hentai.org", "123456", "abcdef1234"),
        ),
        (
            "https://exhentai.org/g/123456/abcdef1234",
            ("exhentai.org", "123456", "abcdef1234"),
        ),
        ("https://exhentai.org/not/a/gallery", ("", "", "")),
        ("g/123456/abcdef1234", ("", "", "")),
        (
            "https://exhentai.org/g/123456/abcdef1234/?p=2#frag",
            ("exhentai.org", "123456", "abcdef1234"),
        ),
        ("https://exhentai.org//g/1/tok", ("", "", "")),
        ("ftp://exhentai.org/g/1/tok/", ("", "", "")),
    ];
    for (input, (domain, id, token)) in cases {
        assert_eq!(
            parse_gallery_url(input),
            (domain.to_string(), id.to_string(), token.to_string()),
            "input={input:?}"
        );
    }
}

#[test]
fn gallery_detail_classifies_auth_pages() {
    let cases = [
        (
            "<html><head></head><body></body></html>",
            DetailClass::SadPanda,
        ),
        (
            "<html><body>This IP address has been temporarily banned</body></html>",
            DetailClass::IPBanned,
        ),
        (
            r#"<html><body><div id="gn">ok</div></body></html>"#,
            DetailClass::Ok,
        ),
    ];
    for (html, want) in cases {
        let (_, got) = parse_gallery_detail("https://exhentai.org/g/1/tok/", html.as_bytes());
        assert_eq!(got, want);
    }
}

#[test]
fn gallery_detail_fields_and_entities() {
    let page = details_html(2);
    let (detail, class) =
        parse_gallery_detail("https://e-hentai.org/g/123456/abcdef1234/", page.as_bytes());
    assert_eq!(class, DetailClass::Ok);
    assert_eq!(detail.domain, "e-hentai.org");
    assert_eq!(detail.gallery_id, 123456);
    assert_eq!(detail.token, "abcdef1234");
    assert_eq!(detail.cover, "https://cdn.example/cover.jpg");
    assert_eq!(detail.title, "Test Gallery");
    assert_eq!(detail.title_jpn, "テスト");
    assert_eq!(detail.cat, "Doujinshi");
    assert_eq!(detail.uploader, "uploader");
    assert_eq!(detail.posted, "2024-01-02 03:04");
    assert_eq!(detail.parent, 123456);
    assert_eq!(detail.visible, "Visible");
    assert_eq!(detail.language, "Japanese");
    assert_eq!(detail.translated, "TR");
    assert_eq!(detail.file_size, "12.3 MB");
    assert_eq!(detail.length, 24);
    assert_eq!(detail.favorited, 99);
    assert_eq!(detail.rating_count, 321);
    assert_eq!(detail.rating, 4.75);
    assert_eq!(detail.torrent_count, 7);
    assert_eq!(detail.tags.len(), 2);
    assert_eq!(detail.tags[0].namespace, "artist");
    assert_eq!(detail.tags[0].name, "tag-0");
    assert_eq!(detail.tags[1].name, "tag-1");
}

#[test]
fn gallery_detail_without_tbody() {
    let page = details_html(3)
        .replace("<tbody>", "")
        .replace("</tbody>", "");
    let (detail, class) =
        parse_gallery_detail("https://e-hentai.org/g/123456/abcdef1234/", page.as_bytes());
    assert_eq!(class, DetailClass::Ok);
    assert_eq!(detail.length, 24);
    assert_eq!(detail.favorited, 99);
    assert_eq!(detail.posted, "2024-01-02 03:04");
    assert_eq!(detail.language, "Japanese");
    assert_eq!(detail.translated, "TR");
    assert_eq!(detail.tags.len(), 3);
    assert_eq!(detail.tags[0].namespace, "artist");
    assert_eq!(detail.tags[0].name, "tag-0");
}

#[test]
fn gallery_detail_missing_fields_and_empty_input() {
    let html = r#"<html><body><div id="gn">Only title</div></body></html>"#;
    let (detail, class) = parse_gallery_detail("https://exhentai.org/g/2/tok/", html.as_bytes());
    assert_eq!(class, DetailClass::Ok);
    assert_eq!(detail.title, "Only title");
    assert!(detail.tags.is_empty());
    assert_eq!(detail.parent, 0);
    assert_eq!(detail.length, 0);
    assert_eq!(detail.favorited, 0);
    assert_eq!(detail.rating, 0.0);
    assert_eq!(detail.gallery_id, 2);
    assert_eq!(detail.token, "tok");
    assert_eq!(detail.domain, "exhentai.org");

    let (empty_detail, empty_class) =
        parse_gallery_detail("https://exhentai.org/g/1/tok/", b"  \n");
    assert_eq!(empty_class, DetailClass::SadPanda);
    assert_eq!(empty_detail.title, "");
    let err = parse_gallery_detail_with_error("https://exhentai.org/g/1/tok/", b"").unwrap_err();
    assert!(err.is(ErrorKind::EmptyInput));
    assert!(err.is(ErrorKind::Parse));
}

#[test]
fn gallery_document_thumbnail_sprite() {
    let html = r#"<html><body><div id="gdt" class="gt200">
	<a href="https://exhentai.org/s/aaa/1-1"><div><div title="Page 1: 01.png" style="width:200px;height:282px;background:transparent url(https://cdn.hath.network/x/1-0.webp) -0px 0 no-repeat"></div><div>Page 1</div></div></a>
	<a href="https://exhentai.org/s/bbb/1-2"><div><div title="Page 2: 02.png" style="width:200px;height:282px;background:transparent url(https://cdn.hath.network/x/1-0.webp) -200px 0 no-repeat"></div><div>Page 2</div></div></a>
	<a href="https://exhentai.org/s/ccc/1-3"><div><div>Page 3</div></div></a>
	</div></body></html>"#;
    let (page_urls, thumbnails) = extract_gallery_pages(html.as_bytes());
    assert_eq!(page_urls.len(), 3);
    assert_eq!(page_urls[0], "https://exhentai.org/s/aaa/1-1");
    let thumb = &thumbnails[1];
    assert_eq!(thumb.sprite_url, "https://cdn.hath.network/x/1-0.webp");
    assert_eq!(
        (thumb.x, thumb.y, thumb.width, thumb.height),
        (200, 0, 200, 282)
    );
    assert_eq!(thumbnails[2].sprite_url, "");
}

#[test]
fn gallery_document_edges() {
    let data = r#"<html><body>
<div class="gpc">Showing 1 - 3 of 1,234 images</div>
<div id="gdt">
<a href="https://exhentai.org/s/a/1-1?x=1&amp;y=2"><div><div style="width:200px;height:282px;background:transparent url(https://cdn.example/1-0.webp) --200px --4px no-repeat"></div></div></a>
<a href="https://exhentai.org/s/b/1-2"><div><div>no style</div></div></a>
<a href=""><div><div style="width:1px;height:1px;background:url(x) 0 0"></div></div></a>
<a href="https://exhentai.org/s/c/1-3"><div><div style="width:4px;height:4px;background:url(y) -4px 0"></div></div>
</div></body></html>"#;
    let (total, urls, thumbs) = parse_gallery_document(data.as_bytes());
    assert_eq!(total, 1234);
    assert_eq!(urls.len(), 3);
    assert_eq!(thumbs.len(), 3);
    assert_eq!(urls[0], "https://exhentai.org/s/a/1-1?x=1&y=2");
    assert_eq!(thumbs[0].sprite_url, "");
    assert_eq!(thumbs[1].sprite_url, "");
    assert_eq!((thumbs[2].x, thumbs[2].width, thumbs[2].height), (4, 4, 4));
    assert_eq!(gallery_total_images(data.as_bytes()), 1234);

    let err = parse_gallery_document_with_error(b"").unwrap_err();
    assert!(err.is(ErrorKind::EmptyInput));
}

#[test]
fn page_url_gallery_id_cases() {
    let cases = [
        ("https://exhentai.org/s/aaa/123-38", Some(123)),
        ("https://exhentai.org/s/bbb/999999-1", Some(999999)),
        ("https://exhentai.org/g/123/tok/", None),
        ("https://exhentai.org/s/aaa/notanumber-1", None),
        ("", None),
    ];
    for (url, want) in cases {
        assert_eq!(page_url_gallery_id(url), want, "url={url:?}");
    }
}

#[test]
fn nl_fallback_url_cases() {
    let cases = [
        (
            "https://exhentai.org/s/abc123/123456-1",
            "return nl('SZF-483294')",
            "https://exhentai.org/s/abc123/123456-1?nl=SZF-483294",
        ),
        (
            "https://exhentai.org/s/abc123/123456-1?param=value",
            "return nl('XYZ-999')",
            "https://exhentai.org/s/abc123/123456-1?param=value&nl=XYZ-999",
        ),
        ("https://exhentai.org/s/abc123/123456-1", "", ""),
        (
            "https://exhentai.org/s/abc123/123456-1",
            "return somethingElse('test')",
            "",
        ),
        ("://invalid", "return nl('ABC-123')", ""),
    ];
    for (page_url, onclick, expected) in cases {
        assert_eq!(
            build_nl_fallback_url(page_url, onclick),
            expected,
            "page={page_url:?} onclick={onclick:?}"
        );
    }
}

#[test]
fn page_image_edge_cases() {
    let (_, _, ok) = parse_page_image(
        br#"<html><body><img id="img"><img id="img" src="late.webp"></body></html>"#,
    );
    assert!(!ok);
    let (img, onclick, ok) = parse_page_image(
        br#"<html><body><img id="img" src="a.webp"><a id="loadfail" onclick="return nl('X')">x</a><a id="loadfail" onclick="return nl('Y')">y</a></body></html>"#,
    );
    assert!(ok);
    assert_eq!(img, "a.webp");
    assert_eq!(onclick, "return nl('X')");
    let (_, _, ok) = parse_page_image(br#"<html><body>no image</body></html>"#);
    assert!(!ok);
    let err = parse_page_image_with_error(b"   ").unwrap_err();
    assert!(err.is(ErrorKind::EmptyInput));
}

#[test]
fn my_tags_parses_fixture_and_redacts() {
    let snapshot = parse_my_tags(MY_TAGS_FIXTURE.as_bytes()).unwrap();
    assert_eq!(snapshot.api_uid, 12345);
    assert_eq!(snapshot.api_key, "deadbeefcafe12345678");
    assert_eq!(snapshot.tagset_id, 1);
    assert_eq!(snapshot.tagset_color, "");
    assert_eq!(snapshot.tags.len(), 3);

    let by_id: std::collections::HashMap<i64, &UserTag> =
        snapshot.tags.iter().map(|t| (t.tag_id, t)).collect();
    let chinese = by_id[&3437];
    assert_eq!(chinese.tag, "language:chinese");
    assert!(chinese.watch);
    assert!(!chinese.hide);
    assert_eq!(chinese.color, "");
    assert_eq!(chinese.weight, 90);

    let males = by_id[&304301];
    assert_eq!(males.tag, "male:males only");
    assert!(!males.watch);
    assert!(males.hide);
    assert_eq!(males.weight, -10);

    let colored = by_id[&5354];
    assert_eq!(colored.tag, "male:gender change");
    assert!(colored.watch);
    assert_eq!(colored.color, "#AABBCC");
    assert_eq!(colored.weight, 6);

    let json = serde_json::to_string(&snapshot).unwrap();
    assert!(!json.contains("deadbeefcafe12345678"));
    assert!(!json.contains("api_key"));
    assert!(!json.contains("api_uid"));
    assert!(!json.contains("12345"));
    assert!(!format!("{}", snapshot).contains("deadbeefcafe12345678"));
    assert!(!format!("{:?}", snapshot).contains("deadbeefcafe12345678"));

    let public = snapshot.public();
    assert_eq!(public.tagset_id, 1);
    assert_eq!(public.tags.len(), 3);

    let err = parse_my_tags(b"<html><body><p>login</p></body></html>").unwrap_err();
    assert!(err.is(ErrorKind::MissingCredentials));
    let err = parse_my_tags(b"").unwrap_err();
    assert!(err.is(ErrorKind::EmptyInput));
    assert!(err.is(ErrorKind::Parse));
}

#[test]
fn gallery_torrents_fields() {
    let data = br#"<html><body><div id="torrentinfo"><form>
	<div><input type="hidden" name="gtid" value="42" />
	<table>
	<tr><td><span>Posted:</span> 2026-10-02 06:30</td><td><span>Size:</span> 42.13 MiB</td>
	<td><span>Seeds:</span> 8</td><td><span>Peers:</span> 4</td><td><span>Downloads:</span> 12</td></tr>
	<tr><td><span>Uploader:</span> someone</td></tr>
	<tr><td><a href="https://exhentai.org/torrent/42/a.torrent">  Test Name.torrent  </a></td></tr>
	</table></div></form></div></body></html>"#;
    let torrents = parse_gallery_torrents(data);
    assert_eq!(torrents.len(), 1);
    let got = &torrents[0];
    assert_eq!(got.gtid, "42");
    assert_eq!(got.posted, "2026-10-02 06:30");
    assert_eq!(got.size, "42.13 MiB");
    assert_eq!(got.seeds, 8);
    assert_eq!(got.peers, 4);
    assert_eq!(got.downloads, 12);
    assert_eq!(got.uploader, "someone");
    assert_eq!(got.name, "Test Name.torrent");
    assert_eq!(
        got.download_url,
        "https://exhentai.org/torrent/42/a.torrent"
    );
    let json = serde_json::to_string(got).unwrap();
    assert!(!json.contains("download_url"));
}

#[test]
fn gallery_torrents_skips_blocks_without_gtid() {
    let data = br#"<html><body><div id="torrentinfo"><form>
	<div><table><tr><td>no id</td></tr></table></div>
	<div><input name="gtid" value="7" /><a href="/torrent/7/b.torrent">b</a></div>
	</form></div></body></html>"#;
    let torrents = parse_gallery_torrents(data);
    assert_eq!(torrents.len(), 1);
    assert_eq!(torrents[0].gtid, "7");
    assert_eq!(torrents[0].name, "b");

    let err = parse_gallery_torrents_with_error(b"").unwrap_err();
    assert!(err.is(ErrorKind::EmptyInput));
    let err = parse_gallery_torrents_with_error(b"<html><body>hello</body></html>").unwrap_err();
    assert!(err.is(ErrorKind::Parse));
}

#[test]
fn gallery_torrent_info_fields() {
    let data = br#"<html><body><table id="ett">
	<tr><td>Posted</td><td>2026-10-02 06:30</td><td>Seeds</td><td>9</td></tr>
	<tr><td>Uploader</td><td>someone</td><td>DLers</td><td>5</td></tr>
	<tr><td>Size</td><td>42.13 MiB</td><td>Completes</td><td>12</td></tr>
	</table>
	<div id="etd"> A comment. </div>
	<a href="https://exhentai.org/torrent/1/personal.torrent">Personalized Torrent</a>
	<a href="https://exhentai.org/torrent/1/redistributable.torrent">Redistributable Torrent</a>
	</body></html>"#;
    let got = parse_gallery_torrent_info(data);
    assert_eq!(got.info.posted, "2026-10-02 06:30");
    assert_eq!(got.info.seeds, 9);
    assert_eq!(got.info.uploader, "someone");
    assert_eq!(got.info.dlers, 5);
    assert_eq!(got.info.size, "42.13 MiB");
    assert_eq!(got.info.completes, 12);
    assert_eq!(got.info.comments, "A comment.");
    assert!(got.info.personalized);
    assert_eq!(
        got.personalized_url,
        "https://exhentai.org/torrent/1/personal.torrent"
    );
    assert_eq!(
        got.redistributable_url,
        "https://exhentai.org/torrent/1/redistributable.torrent"
    );
    let err = parse_gallery_torrent_info_with_error(b" ").unwrap_err();
    assert!(err.is(ErrorKind::EmptyInput));
}

#[test]
fn listing_compact_fields() {
    let results = parse_gallery_list(&compact_listing_html(2)).unwrap();
    assert_eq!(results.len(), 2);
    let got = &results[0];
    assert_eq!(got.domain, "exhentai.org");
    assert_eq!(got.gallery_id, 3000);
    assert_eq!(got.token, "tok0000");
    assert_eq!(got.cat, "Doujinshi");
    assert_eq!(got.cover, "https://cdn.example/thumb0.jpg");
    assert_eq!(got.posted, "2024-01-01");
    assert_eq!(got.rating, 3.0);
    assert_eq!(got.url, "https://exhentai.org/g/3000/tok0000/");
    assert_eq!(got.title, "Gallery 0");
    assert_eq!(got.tags, vec!["female:yuri".to_string()]);
    assert_eq!(got.uploader, "user0");
    assert_eq!(got.pages, 10);
}

#[test]
fn listing_thumbnail_and_extended_fields() {
    let results = parse_gallery_list(&thumbnail_listing_html(1)).unwrap();
    assert_eq!(results.len(), 1);
    let got = &results[0];
    assert_eq!(got.gallery_id, 4000);
    assert_eq!(got.token, "tok0000");
    assert_eq!(got.cat, "Doujinshi");
    assert_eq!(got.title, "Gallery 0");
    assert_eq!(got.cover, "https://cdn.example/t0.jpg");
    assert_eq!(got.posted, "2024-01-01");
    assert_eq!(got.pages, 10);
    assert_eq!(got.uploader, "user0");
    assert_eq!(got.rating, 4.0);

    let results = parse_gallery_list(&extended_listing_html(1)).unwrap();
    assert_eq!(results.len(), 1);
    let got = &results[0];
    assert_eq!(got.gallery_id, 5000);
    assert_eq!(got.token, "tok0000");
    assert_eq!(got.title, "Gallery 0");
    assert_eq!(got.cat, "Doujinshi");
    assert_eq!(got.cover, "https://cdn.example/e0.jpg");
    assert_eq!(got.posted, "2024-01-01");
    assert_eq!(got.pages, 10);
    assert_eq!(got.uploader, "user0");
    assert_eq!(
        got.tags,
        vec!["female:yuri".to_string(), "language:english".to_string()]
    );
}

#[test]
fn listing_extended_lazy_cover_prefers_data_src() {
    let mut page = String::from_utf8(extended_listing_html(1)).unwrap();
    page = page.replacen(
        r#"<img src="https://cdn.example/e0.jpg" />"#,
        r#"<img src="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==" data-src="https://cdn.example/lazy0.jpg" />"#,
        1,
    );
    let results = parse_gallery_list(page.as_bytes()).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].cover, "https://cdn.example/lazy0.jpg");
}

#[test]
fn listing_without_tbody_and_entities() {
    let mut page = String::from_utf8(compact_listing_html(1)).unwrap();
    page = page.replacen("<tbody>", "", 1);
    page = page.replacen("</tbody>", "", 1);
    page = page.replacen("Gallery 0", "Gallery &amp; 0", 1);
    page = page.replacen(
        r#"title="female:yuri""#,
        r#"title="female:yuri &amp; more""#,
        1,
    );
    let results = parse_gallery_list(page.as_bytes()).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].title, "Gallery & 0");
    assert_eq!(results[0].tags, vec!["female:yuri & more".to_string()]);
}

#[test]
fn listing_empty_table() {
    let err = parse_gallery_list(
        br#"<html><body><table class="itg gltc"><tbody></tbody></table></body></html>"#,
    )
    .unwrap_err();
    assert!(err.is(ErrorKind::NoResultsTable));
    assert!(err.is(ErrorKind::Parse));
    let results = parse_gallery_list(
        br#"<html><body><table class="itg gltc"><tbody><tr><th>header</th></tr></tbody></table></body></html>"#,
    )
    .unwrap();
    assert!(results.is_empty());
}

#[test]
fn search_fields_and_no_hits() {
    let page = parse_list_page_with_error(&search_html(2), true).unwrap();
    assert!(page.results_found);
    assert!(page.search_total_ok);
    assert_eq!(page.search_total, 1000);
    assert_eq!(page.no_hits, "");
    assert_eq!(page.results.len(), 2);
    let r = &page.results[0];
    assert_eq!(r.gallery_id, 6000);
    assert_eq!(r.token, "stok0000");
    assert_eq!(r.title, "Search 0");
    assert_eq!(r.tags, vec!["tag:one".to_string()]);
    assert_eq!(r.posted, "2024-02-02");
    assert_eq!(r.pages, 20);
    assert_eq!(r.uploader, "su0");

    let no_hits_html = r#"<html><body><div class="ido"><div><div class="searchtext"><p>Results</p></div></div><div><p>No unfiltered results found.</p></div></div></body></html>"#;
    let page = parse_list_page_with_error(no_hits_html.as_bytes(), true).unwrap();
    assert!(!page.results_found);
    assert!(page.no_hits.contains("No unfiltered"));
}

#[test]
fn search_total_formats() {
    let page = |text: &str| {
        format!(
            r#"<html><body><div class="ido"><div></div><div><div class="searchtext"><p>{}</p></div></div></div></body></html>"#,
            text
        )
    };
    assert_eq!(
        parse_search_total(page("Found 1,234 results").as_bytes()),
        (1234, true)
    );
    assert_eq!(
        parse_search_total(page("Found thousands of results").as_bytes()),
        (9999, true)
    );
    assert_eq!(
        parse_search_total(page("nothing here").as_bytes()),
        (0, false)
    );
    assert_eq!(
        parse_search_total_text("Found about 12 results"),
        (12, true)
    );
    assert_eq!(parse_search_total_text("Found 5 results"), (5, true));
    assert_eq!(parse_search_total_text("nope"), (0, false));
    let err = parse_list_page_with_error(b"", true).unwrap_err();
    assert!(err.is(ErrorKind::EmptyInput));
}

#[test]
fn listing_nav_and_next_url() {
    let nav_html = r#"<html><head></head><body><script type="text/javascript">
var prevurl="https://exhentai.org/?f_search=x&prev=1814200";
var nexturl="https://exhentai.org/?f_search=x&next=1813761";
var maxdate="2026-10-01";
var mindate="2007-03-20";
var rangeurl="https://exhentai.org/?f_search=x";
var rangemin=74;
var rangemax=80;
var rangespan=2;
</script></body></html>"#;
    let nav = parse_listing_nav(nav_html.as_bytes());
    assert_eq!(nav.prev, "1814200");
    assert_eq!(nav.next, "1813761");
    assert_eq!(nav.min_date, "2007-03-20");
    assert_eq!(nav.max_date, "2026-10-01");
    assert_eq!((nav.range_min, nav.range_max, nav.range_span), (74, 80, 2));

    let nav = parse_listing_nav_bytes(b"var rangemin=12x;var rangemax=-3;var rangespan=;");
    assert_eq!(nav.range_min, 12);
    assert_eq!(nav.range_max, 0);
    assert_eq!(nav.range_span, 0);

    let nav = parse_listing_nav_bytes(b"var mindate=\"2026-01-01");
    assert_eq!(nav, ListingNav::default());

    let nav = parse_listing_nav_bytes(b"var prevurl=\"?prev=9\";var nexturl=\"?next=8\"");
    assert_eq!(nav.prev, "9");
    assert_eq!(nav.next, "8");

    let nav = parse_listing_nav(b"<html><body></body></html>");
    assert_eq!(nav, ListingNav::default());

    let extract = |html: &str| extract_next_url(html.as_bytes());
    assert_eq!(
        extract(
            r#"<html><body><a id="unext" href="/?next=2">Next &gt;</a><a href="/?other=1">Next &gt;</a></body></html>"#
        ),
        "/?next=2"
    );
    assert_eq!(
        extract(r#"<html><body><a rel="next" href="/?next=5">anything</a></body></html>"#),
        "/?next=5"
    );
    assert_eq!(
        extract(r#"<html><body><a href="/?next=7">Next &gt;</a></body></html>"#),
        "/?next=7"
    );
    assert_eq!(
        extract(r#"<html><body><a href="/?x=1">Prev</a></body></html>"#),
        ""
    );
}

#[test]
fn listing_nav_and_pagination_from_compact_page() {
    let page = parse_gallery_list(&compact_listing_html(1)).unwrap();
    assert_eq!(page.len(), 1);
    let page = parse_list_page(&compact_listing_html(2), false);
    assert!(page.results_found);
    assert_eq!(page.results.len(), 2);
    assert_eq!(page.next_url, "https://exhentai.org/?next=9999");
    assert_eq!(page.nav.prev, "1");
    assert_eq!(page.nav.next, "2");
    let pag = page.pagination();
    assert_eq!(pag.prev, "1");
    assert_eq!(pag.next, "2");
    assert_eq!(pag.next_url, "https://exhentai.org/?next=9999");
    let from_dnext = parse_list_page(
        br#"<html><body><div class="ido"><div></div><div><table class="itg gltc"><tr><td class="gl3c glname"><a href="https://exhentai.org/g/1/tok/"><div class="glink">T</div></a></td></tr></table><a id="dnext" href="https://exhentai.org/?next=9999">Next &gt;</a></div></div></body></html>"#,
        false,
    );
    assert_eq!(from_dnext.next_url, "https://exhentai.org/?next=9999");
}

#[test]
fn build_search_query_cases() {
    let min10 = Some(10);
    let max200 = Some(200);
    let min0 = Some(0);
    type ExpectedParams = Vec<(&'static str, &'static str)>;
    type SearchCase = (
        &'static str,
        &'static str,
        Vec<&'static str>,
        Option<SearchOptions>,
        ExpectedParams,
    );
    let cases: Vec<SearchCase> = vec![
        (
            "basic keyword only",
            "yuri",
            vec![],
            None,
            vec![("f_search", "yuri")],
        ),
        (
            "keyword with categories",
            "test",
            vec!["doujinshi"],
            None,
            vec![("f_search", "test"), ("f_cats", "1021")],
        ),
        (
            "page range",
            "test",
            vec![],
            Some(SearchOptions {
                min_pages: min10,
                max_pages: max200,
                ..SearchOptions::default()
            }),
            vec![
                ("f_search", "test"),
                ("advsearch", "1"),
                ("f_spf", "10"),
                ("f_spt", "200"),
            ],
        ),
        (
            "min rating",
            "test",
            vec![],
            Some(SearchOptions {
                min_rating: Some(4),
                ..SearchOptions::default()
            }),
            vec![("f_search", "test"), ("advsearch", "1"), ("f_srdd", "4")],
        ),
        (
            "has torrent",
            "test",
            vec![],
            Some(SearchOptions {
                has_torrent: true,
                ..SearchOptions::default()
            }),
            vec![("f_search", "test"), ("advsearch", "1"), ("f_sto", "on")],
        ),
        (
            "include expunged",
            "test",
            vec![],
            Some(SearchOptions {
                include_expunged: true,
                ..SearchOptions::default()
            }),
            vec![("f_search", "test"), ("advsearch", "1"), ("f_sh", "on")],
        ),
        (
            "disable filters",
            "test",
            vec![],
            Some(SearchOptions {
                disable_language_filter: true,
                disable_uploader_filter: true,
                disable_tag_filter: true,
                ..SearchOptions::default()
            }),
            vec![
                ("f_search", "test"),
                ("advsearch", "1"),
                ("f_sfl", "on"),
                ("f_sfu", "on"),
                ("f_sft", "on"),
            ],
        ),
        (
            "combined advanced search",
            "o:3d$",
            vec![],
            Some(SearchOptions {
                min_pages: min10,
                max_pages: max200,
                min_rating: Some(4),
                has_torrent: true,
                ..SearchOptions::default()
            }),
            vec![
                ("f_search", "o:3d$"),
                ("advsearch", "1"),
                ("f_spf", "10"),
                ("f_spt", "200"),
                ("f_srdd", "4"),
                ("f_sto", "on"),
            ],
        ),
        (
            "empty opts no advanced",
            "test",
            vec![],
            Some(SearchOptions::default()),
            vec![("f_search", "test")],
        ),
        (
            "only min pages",
            "test",
            vec![],
            Some(SearchOptions {
                min_pages: Some(5),
                ..SearchOptions::default()
            }),
            vec![("f_search", "test"), ("advsearch", "1"), ("f_spf", "5")],
        ),
        (
            "only max pages",
            "test",
            vec![],
            Some(SearchOptions {
                max_pages: Some(100),
                ..SearchOptions::default()
            }),
            vec![("f_search", "test"), ("advsearch", "1"), ("f_spt", "100")],
        ),
        (
            "zero page bounds treated as unset",
            "test",
            vec![],
            Some(SearchOptions {
                min_pages: min0,
                max_pages: min0,
                ..SearchOptions::default()
            }),
            vec![("f_search", "test")],
        ),
        (
            "tags search",
            "yuri",
            vec![],
            Some(SearchOptions {
                tags: vec!["female:yuri".to_string(), " language:english ".to_string()],
                ..SearchOptions::default()
            }),
            vec![
                ("f_search", "yuri tag:female:yuri tag:language:english"),
                ("advsearch", "1"),
            ],
        ),
    ];
    for (name, keyword, cats, opts, expected) in cases {
        let got = build_search_query(keyword, &cats, opts.as_ref());
        for (key, want) in &expected {
            assert_eq!(got.get(key), Some(*want), "case {name}: key {key}");
        }
        assert_eq!(got.len(), expected.len(), "case {name}: unexpected params");
    }
}

#[test]
fn site_parsing_aliases() {
    for name in ["", "e-hentai", "EHentai", "e-hentai.org", "eh"] {
        assert_eq!(Site::parse(name).unwrap(), Site::EHentai, "name={name}");
    }
    for name in ["exhentai", "ex-hentai", "EXHENTAI.ORG", "ex"] {
        assert_eq!(Site::parse(name).unwrap(), Site::ExHentai, "name={name}");
    }
    let err = Site::parse("unknown").unwrap_err();
    assert!(err.is(ErrorKind::InvalidConfig));
}

#[test]
fn scanner_nesting_ancestry_and_tokens() {
    let mut s =
        Scanner::new(br#"<div id="outer" class="a b"><p>hi <span id="inner">x</span></p></div>"#);
    let mut text_in_span = false;
    let mut text_in_div = false;
    while s.next() {
        let tok = s.token().clone();
        if tok.token_type == TokenType::Text && tok.text == "x" {
            text_in_span = s.in_id("inner");
            text_in_div = s.in_tag("div") && s.current_is("span");
            assert!(s.parent_is("p"));
        }
        if tok.token_type == TokenType::StartTag && tok.tag == "span" {
            assert!(s.parent_is("p"));
            assert!(!s.parent_id_is("outer"));
            assert_eq!(s.depth(), 3);
        }
    }
    assert!(text_in_span && text_in_div);
}

#[test]
fn scanner_void_self_closing_and_raw_text() {
    let mut s = Scanner::new(br#"<div><img src="a"><br/><input value="x"/><span/></div>"#);
    let mut depth_at_span = 0usize;
    let mut depth_after_void = 0usize;
    while s.next() {
        let tok = s.token().clone();
        match tok.tag.as_str() {
            "img" | "br" | "input" => {
                assert!(!s.in_tag(&tok.tag));
                depth_after_void = s.depth();
            }
            "span" => {
                assert_eq!(tok.token_type, TokenType::SelfClosingTag);
                depth_at_span = s.depth();
            }
            _ => {}
        }
    }
    assert_eq!(depth_at_span, 2);
    assert_eq!(depth_after_void, 1);
    assert_eq!(s.depth(), 0);

    let html = br#"<script>var x = "<div>"; if (a < b) {}</script><p>ok</p>"#;
    let mut s = Scanner::new(html);
    let mut script_text = String::new();
    let mut body_text = String::new();
    while s.next() {
        let in_script = s.in_tag("script");
        let tok = s.token();
        if tok.token_type == TokenType::Text {
            if in_script {
                script_text.push_str(&tok.text);
            } else {
                body_text.push_str(&tok.text);
            }
        }
    }
    assert_eq!(script_text, r#"var x = "<div>"; if (a < b) {}"#);
    assert_eq!(body_text, "ok");
}

#[test]
fn scanner_entities_malformed_and_filtered() {
    let mut s = Scanner::new(br#"<a href="/?x=1&amp;y=2" title="a &quot;b&quot;">A &amp; B</a>"#);
    let mut toks = Vec::new();
    let mut text = String::new();
    while s.next() {
        let tok = s.token().clone();
        if tok.token_type == TokenType::Text {
            text.push_str(&tok.text);
        } else {
            toks.push(tok);
        }
    }
    assert_eq!(toks.len(), 2);
    assert_eq!(toks[0].attr("href").as_deref(), Some("/?x=1&y=2"));
    assert_eq!(toks[0].attr_or("title", ""), r#"a "b""#);
    assert_eq!(text, "A & B");

    let mut s = Scanner::new(br#"<div><span><b>x</span>y</div>"#);
    let mut saw_y = false;
    while s.next() {
        let tok = s.token().clone();
        if tok.text == "y" {
            saw_y = true;
            assert!(!s.in_tag("span"));
            assert!(!s.in_tag("b"));
            assert!(s.in_tag("div"));
        }
    }
    assert!(saw_y);

    assert!(htmlscan::has_class("a b c", "b"));
    assert!(!htmlscan::has_class("a b c", "bc"));
    assert!(!htmlscan::has_class("", "a"));
    assert!(htmlscan::has_class("  x  ", "x"));

    let mut s = Scanner::new_filtered(
        br#"<div id="x" class="a b" style="color:red" data-other="1"><span>x</span></div>"#,
        &["ID", "class"],
    );
    assert!(s.next());
    let tok = s.token();
    assert_eq!(tok.id(), "x");
    assert!(tok.class_has("b"));
    assert!(!tok.has_attr("style"));
    assert!(!tok.has_attr("data-other"));
    assert!(s.in_id("x") && s.in_class("b"));

    let mut s = Scanner::new_filtered(br#"<div id="x"><span>y</span></div>"#, &[]);
    assert!(s.next());
    assert!(s.token().attrs.is_empty());
    assert!(s.in_id("x"));
}

#[test]
fn parsers_return_early_after_matching_structures() {
    // Listing: a result table after the navigation script is not read.
    let mut listing = String::from_utf8(compact_listing_html(2)).unwrap();
    let pos = listing.find("</body>").unwrap();
    listing.insert_str(
        pos,
        r#"<table class="itg gltc"><tbody><tr><td class="gl3c glname"><a href="https://exhentai.org/g/9999/tok/"><div class="glink">Late</div></a></td></tr></tbody></table>"#,
    );
    let results = parse_gallery_list(listing.as_bytes()).unwrap();
    assert_eq!(results.len(), 2);

    // Gallery detail: a later title element after the completed tag list is ignored.
    let mut detail = details_html(2);
    let pos = detail.find("</body>").unwrap();
    detail.insert_str(pos, r#"<div id="gn">Late Title</div>"#);
    let (parsed, class) = parse_gallery_detail("https://exhentai.org/g/1/tok/", detail.as_bytes());
    assert_eq!(class, DetailClass::Ok);
    assert_eq!(parsed.title, "Test Gallery");

    // Gallery pages: a second #gdt block after the first one closes is ignored.
    let pages = br#"<html><body><div class="gpc">Showing 1 - 2 of 5 images</div><div id="gdt"><a href="/s/a/1-1">1</a></div><div id="gdt"><a href="/s/a/1-2">2</a></div></body></html>"#;
    let (total, urls, _) = parse_gallery_document(pages);
    assert_eq!(total, 5);
    assert_eq!(urls, vec!["/s/a/1-1".to_string()]);

    // My Tags: usertag rows after the completed forms are ignored.
    let mut mytags = MY_TAGS_FIXTURE.to_string();
    let pos = mytags.find("</body>").unwrap();
    mytags.insert_str(
        pos,
        r#"<div id="usertag_999"><div id="tagpreview_999" class="gt" title="late:tag"></div></div>"#,
    );
    let snapshot = parse_my_tags(mytags.as_bytes()).unwrap();
    assert!(snapshot.tags.iter().all(|tag| tag.tag != "late:tag"));

    // Torrents: blocks after the first #torrentinfo container are ignored.
    let torrents = br#"<html><body><div id="torrentinfo"><form><div><input name="gtid" value="1" /><a href="/torrent/1/a.torrent">A</a></div></form></div><div id="torrentinfo"><form><div><input name="gtid" value="2" /></div></form></div></body></html>"#;
    let parsed = parse_gallery_torrents(torrents);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].gtid, "1");

    // Torrent info: a second #torrentinfo container does not overwrite fields.
    let info = br#"<html><body><div id="torrentinfo"><table id="ett"><tr><td>Seeds</td><td>9</td></tr></table><a href="/torrent/1/p.torrent">Personalized Torrent</a></div><div id="torrentinfo"><table id="ett"><tr><td>Seeds</td><td>99</td></tr></table></div></body></html>"#;
    let parsed = parse_gallery_torrent_info(info);
    assert_eq!(parsed.info.seeds, 9);
    assert!(parsed.info.personalized);
}

#[test]
fn fuzz_robustness_seeds_and_truncation() {
    let seeds: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"<".to_vec(),
        b"<html>".to_vec(),
        b"<html><head></head><body></body></html>".to_vec(),
        br#"<html><body><div id="gn">x</div><div id="gdd"><table><tr><td class="gdt2">1 page</td></tr></table></div>"#.to_vec(),
        br#"<html><body><div class="gpc">Showing 1 - 20 of 506 images</div><div id="gdt"><a href="/s/a/1-1"><div><div style="width:200px;height:282px;background:url(x) -0px 0"></div></div></a></div></body></html>"#.to_vec(),
        br#"<html><body><div class="ido"><div></div><div><div class="searchtext"><p>Found 1 results</p></div><table class="itg gltc"><tr><td class="gl3c"><a href="https://exhentai.org/g/1/tok/"><div class="glink">t</div></a></td></tr></table></div></div></body></html>"#.to_vec(),
        br#"<html><body><table class="itg gltm"><tr><td class="gl3m"><a href="/g/1/t/">t</a></td></tr></table></body></html>"#.to_vec(),
        br#"<html><body><table class="itg glte"><tr><td class="gl1e"><img src="x"></td><td class="gl2e"><div class="gl3e"><div class="cn">c</div></div><div class="gl4e"><div class="glink">t</div></div></td></tr></table></body></html>"#.to_vec(),
        br#"<html><body><img id="img" src="x"><a id="loadfail" onclick="return nl('A-1')">r</a>"#.to_vec(),
        br#"<html><body><div id="torrentinfo"><form><div><input name="gtid" value="1"><table><tr><td><span>Size:</span> 1 MB</td></tr></table></div></form></div>"#.to_vec(),
        br#"<html><body><table id="ett"><tr><td>Posted</td><td>2020</td></tr></table><div id="etd">c</div></body>"#.to_vec(),
        br#"<html><body><form id="usertag_form"><div id="usertag_1"><div id="tagpreview_1" title="a:b"></div></div></form><script>var apiuid = 1; var apikey = "ab";</script>"#.to_vec(),
        br#"<div><span><b><!-- unclosed <a href=""#.to_vec(),
        br#"<script>var nexturl="?next=1";var prevurl="?prev=2";var rangemin=99;"#.to_vec(),
        "<div>".repeat(2000).into_bytes(),
        "a".repeat(10000).into_bytes(),
        b"not html at all \x00\xff".to_vec(),
    ];

    for seed in &seeds {
        let _ = parse_gallery_detail("https://exhentai.org/g/1/tok/", seed);
        let _ = parse_gallery_detail_with_error("https://exhentai.org/g/1/tok/", seed);
        let _ = parse_gallery_document(seed);
        let _ = parse_gallery_document_with_error(seed);
        let _ = parse_list_page(seed, true);
        let _ = parse_list_page(seed, false);
        let _ = parse_list_page_with_error(seed, true);
        let _ = parse_list_page_with_error(seed, false);
        let _ = parse_page_image(seed);
        let _ = parse_page_image_with_error(seed);
        let _ = parse_gallery_torrents(seed);
        let _ = parse_gallery_torrents_with_error(seed);
        let _ = parse_gallery_torrent_info(seed);
        let _ = parse_gallery_torrent_info_with_error(seed);
        let _ = parse_my_tags(seed);
        let _ = extract_next_url(seed);
        let _ = parse_listing_nav(seed);
        let _ = parse_search_total(seed);

        let mut s = Scanner::new(seed);
        let mut steps = 0usize;
        while s.next() {
            steps += 1;
            assert!(steps <= seed.len() + 1000, "scanner did not terminate");
            let tok = s.token();
            let _ = tok.class_has("x");
            let _ = s.in_tag("div");
            let _ = s.in_id("gn");
            let _ = s.in_class("x");
            let _ = s.parent_is("div");
            let _ = s.parent_id_is("gn");
            let _ = s.parent_class_has("x");
            let _ = s.current_is("div");
            let _ = s.current_id();
            let _ = s.depth();
        }
        let _ = s.err();
    }

    for raw in [
        "https://exhentai.org/g/123456/abcdef1234/",
        "https://e-hentai.org/g/1/tok",
        "g/1/tok",
        "https://exhentai.org/g/1/tok/?p=1#frag",
        "://bad",
        "https://exhentai.org/g//tok/",
        "/s/a/1-2",
        "",
    ] {
        let _ = parse_gallery_url(raw);
        let _ = page_url_gallery_id(raw);
        let _ = build_nl_fallback_url(raw, "return nl('abc')");
    }

    // Truncate representative pages at many cut points.
    let full_pages = [
        details_html(5),
        String::from_utf8(compact_listing_html(3)).unwrap(),
        String::from_utf8(thumbnail_listing_html(2)).unwrap(),
        String::from_utf8(extended_listing_html(2)).unwrap(),
        String::from_utf8(search_html(2)).unwrap(),
        MY_TAGS_FIXTURE.to_string(),
        r#"<html><body><img id="img" src="x"><a id="loadfail" onclick="return nl('A-1')">r</a></body></html>"#.to_string(),
        r#"<html><body><div id="torrentinfo"><form><div><input name="gtid" value="1"><table><tr><td><span>Size:</span> 1 MB</td></tr></table></div></form></div></body></html>"#.to_string(),
        r#"<html><body><table id="ett"><tr><td>Posted</td><td>2020</td></tr></table><div id="etd">c</div></body></html>"#.to_string(),
    ];
    for page in &full_pages {
        let data = page.as_bytes();
        for n in [
            0,
            1,
            2,
            data.len() / 8,
            data.len() / 4,
            data.len() / 2,
            data.len() * 3 / 4,
            data.len().saturating_sub(1),
            data.len(),
        ] {
            let chunk = &data[..n.min(data.len())];
            let _ = parse_gallery_detail("https://exhentai.org/g/1/tok/", chunk);
            let _ = parse_gallery_document_with_error(chunk);
            let _ = parse_list_page_with_error(chunk, true);
            let _ = parse_list_page_with_error(chunk, false);
            let _ = parse_page_image_with_error(chunk);
            let _ = parse_gallery_torrents_with_error(chunk);
            let _ = parse_gallery_torrent_info_with_error(chunk);
            let _ = parse_my_tags(chunk);
        }
    }
}
