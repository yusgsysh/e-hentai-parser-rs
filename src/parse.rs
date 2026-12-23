//! Small stateless helpers shared by the parsers.

/// Parses a 0-5 rating from a `background-position` style value without
/// compiling a regular expression.
pub fn parse_stars(stars: &str) -> f64 {
    const PREFIX: &str = "background-position:";
    // Work on byte offsets; all delimiters are ASCII and strings are UTF-8.
    let mut remaining = stars;
    loop {
        if remaining.is_empty() {
            return 0.0;
        }
        let Some(idx) = remaining.find(PREFIX) else {
            return 0.0;
        };
        let rest = &remaining[idx + PREFIX.len()..];
        let Some((x, n)) = parse_signed_int(rest) else {
            remaining = rest;
            continue;
        };
        let rest = &rest[n..];
        if !rest.starts_with("px ") {
            remaining = rest;
            continue;
        }
        let Some((y, n)) = parse_negative_int(&rest[3..]) else {
            remaining = rest;
            continue;
        };
        if !rest[3 + n..].starts_with("px") {
            remaining = rest;
            continue;
        }
        let mut rating = 5.0 + (x / 16) as f64;
        match y {
            -1 => {}
            -21 => rating -= 0.5,
            _ => rating -= (y + 1) as f64 / 20.0,
        }
        return rating;
    }
}

/// Parses an optionally-negative decimal integer at the start of `s`.
/// Overflowing inputs are rejected so fuzzed inputs cannot wrap into bogus
/// ratings.
fn parse_signed_int(s: &str) -> Option<(i64, usize)> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut neg = false;
    if i < bytes.len() && bytes[i] == b'-' {
        neg = true;
        i += 1;
    }
    let start = i;
    let mut value: i64 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        let digit = i64::from(bytes[i] - b'0');
        if value > (i64::MAX - digit) / 10 {
            return None;
        }
        value = value * 10 + digit;
        i += 1;
    }
    if i == start {
        return None;
    }
    if neg {
        value = -value;
    }
    Some((value, i))
}

fn parse_negative_int(s: &str) -> Option<(i64, usize)> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'-' {
        return None;
    }
    let (value, n) = parse_signed_int(&s[1..])?;
    if value < 0 {
        return None;
    }
    Some((-value, n + 1))
}

/// Extracts the host and the `/g/<id>/<token>/` parts from an absolute gallery
/// URL. Query strings and fragments are ignored; relative or malformed URLs
/// return empty strings.
pub fn parse_gallery_url(raw: &str) -> (String, String, String) {
    let raw = raw.trim();
    let Some(sep) = raw.find("://") else {
        return (String::new(), String::new(), String::new());
    };
    if sep == 0 {
        return (String::new(), String::new(), String::new());
    }
    let scheme = &raw[..sep];
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return (String::new(), String::new(), String::new());
    }
    let rest = &raw[sep + 3..];
    let Some(slash) = rest.find('/') else {
        return (String::new(), String::new(), String::new());
    };
    if slash == 0 {
        return (String::new(), String::new(), String::new());
    }
    let host = &rest[..slash];
    if host.is_empty()
        || host
            .bytes()
            .any(|b| b == b'@' || b == b' ' || b == b'\t' || b == b'\r' || b == b'\n')
    {
        return (String::new(), String::new(), String::new());
    }
    let mut path = &rest[slash..];
    if let Some(i) = path.find(['?', '#']) {
        path = &path[..i];
    }

    let mut segments = 0usize;
    let mut id: Option<String> = None;
    while !path.is_empty() {
        path = path.strip_prefix('/').unwrap_or(path);
        if path.is_empty() {
            break;
        }
        let seg;
        match path.find('/') {
            Some(next) => {
                seg = &path[..next];
                path = &path[next..];
            }
            None => {
                seg = path;
                path = "";
            }
        }
        match segments {
            0 => {
                if seg != "g" {
                    return (String::new(), String::new(), String::new());
                }
            }
            1 => {
                if seg.is_empty() {
                    return (String::new(), String::new(), String::new());
                }
                id = Some(seg.to_string());
            }
            2 => {
                if seg.is_empty() {
                    return (String::new(), String::new(), String::new());
                }
                return (host.to_string(), id.unwrap_or_default(), seg.to_string());
            }
            _ => {}
        }
        segments += 1;
    }
    (String::new(), String::new(), String::new())
}

/// Returns the `f_cats` value selecting the given categories. Unknown names
/// are ignored; when nothing matches it returns an empty string.
pub fn build_category_filter<S: AsRef<str>>(categories: &[S]) -> String {
    let mut cat: u16 = 0;
    for c in categories {
        cat |= category_bit(c.as_ref());
    }
    if cat == 0 {
        return String::new();
    }
    format!("{}", 1023u16 ^ cat)
}

fn category_bit(c: &str) -> u16 {
    let trimmed = c.trim();
    let mut buf = [0u8; 12];
    let mut n = 0usize;
    for &ch in trimmed.as_bytes() {
        if ch == b'-' || ch == b'_' {
            continue;
        }
        if n >= buf.len() {
            return 0;
        }
        let upper = ch.to_ascii_uppercase();
        buf[n] = upper;
        n += 1;
    }
    let name = match std::str::from_utf8(&buf[..n]) {
        Ok(s) => s,
        Err(_) => return 0,
    };
    match name {
        "MISC" => 1 << 0,
        "DOUJINSHI" => 1 << 1,
        "MANGA" => 1 << 2,
        "ARTISTCG" => 1 << 3,
        "GAMECG" => 1 << 4,
        "IMAGESET" => 1 << 5,
        "COSPLAY" => 1 << 6,
        "ASIANPORN" => 1 << 7,
        "NONH" => 1 << 8,
        "WESTERN" => 1 << 9,
        _ => 0,
    }
}

/// Parses an integer exactly like Go's `strconv.Atoi`: no surrounding
/// whitespace is accepted.
pub(crate) fn parse_i64_exact(raw: &str) -> Option<i64> {
    if raw.is_empty() {
        return None;
    }
    let bytes = raw.as_bytes();
    let mut i = 0;
    let mut neg = false;
    if bytes[0] == b'+' || bytes[0] == b'-' {
        neg = bytes[0] == b'-';
        i = 1;
    }
    if i >= bytes.len() {
        return None;
    }
    let mut value: i64 = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            return None;
        }
        let digit = i64::from(bytes[i] - b'0');
        value = value.checked_mul(10)?.checked_add(digit)?;
        i += 1;
    }
    if neg {
        value.checked_neg()
    } else {
        Some(value)
    }
}

/// Reads a metadata value such as `"24 pages"` or `"1 page"`.
pub(crate) fn parse_suffix_count(raw: &str, unit: &str) -> i64 {
    let value = raw.trim();
    let plural = format!(" {}s", unit);
    let value = value.strip_suffix(&plural).unwrap_or(value);
    let singular = format!(" {}", unit);
    let value = value.strip_suffix(&singular).unwrap_or(value);
    parse_i64_exact(value.trim()).unwrap_or(0)
}
