//! The web interface, which is part of the program. Nothing is read from the
//! disk, so no address can reach another file.

use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};

use super::answer::Answer;
use crate::failure::Refusal;

struct File {
    path: &'static str,
    plain: &'static [u8],
    compressed: Option<&'static [u8]>,
}

include!(concat!(env!("OUT_DIR"), "/web_files.rs"));

const DOCUMENT: &str = "/index.html";
const END_OF_HEAD: &str = "</head>";
/// Names in this folder change with their contents.
const ASSETS: &str = "/assets/";
/// What phones need to show the panel like an app of its own.
const APP: &str = "/app/";

/// Only our own files run, only our own server is asked, and text never turns
/// into code. Images made by the page itself are for saving QR codes.
const PAGE_POLICY: HeaderValue = HeaderValue::from_static(
    "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
     connect-src 'self'; img-src 'self'; manifest-src 'self'; form-action 'self'; base-uri 'none'; \
     frame-ancestors 'none'; require-trusted-types-for 'script'; \
     trusted-types svelte-trusted-html",
);
const CHANGES_WITH_COMPRESSION: HeaderValue = HeaderValue::from_static("accept-encoding");
const BROTLI: HeaderValue = HeaderValue::from_static("br");
const FOREVER: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");

/// A script, style, font or image of the interface.
pub fn asset(method: &Method, path: &str, headers: &HeaderMap) -> Option<Answer> {
    if !method.is_safe() || path == DOCUMENT {
        return None;
    }
    let answer = answer(file(path)?, headers);
    if path.starts_with(ASSETS) {
        Some(answer.with_header(header::CACHE_CONTROL, FOREVER))
    } else {
        Some(answer)
    }
}

/// The page that shows everything. It also explains unknown addresses to
/// people, while programs get the usual refusal.
pub fn page(method: &Method, path: &str, headers: &HeaderMap) -> Option<Answer> {
    if !method.is_safe() || is_for_programs(path) {
        return None;
    }
    let is_known = is_page(path);
    if !is_known && !is_person(headers) {
        return None;
    }
    let status = if is_known {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    };
    let answer = answer(file(DOCUMENT)?, headers).with_status(status);
    Some(answer.with_header(header::CONTENT_SECURITY_POLICY, PAGE_POLICY))
}

/// Explains a refusal to people whose browser opened the address itself. They
/// come back from another website, or got a link from someone.
pub fn refusal(
    refusal: &Refusal,
    method: &Method,
    path: &str,
    headers: &HeaderMap,
) -> Option<Answer> {
    let is_opened = ["/api/auth/", "/cnf/"]
        .iter()
        .any(|start| path.starts_with(start));
    if !method.is_safe() || !is_opened || !is_person(headers) {
        return None;
    }
    let document = str::from_utf8(file(DOCUMENT)?.plain).ok()?;
    let (head, rest) = document.split_once(END_OF_HEAD)?;
    let explanation = escape(&refusal.message);
    let page =
        format!("{head}<meta name=\"refusal\" content=\"{explanation}\" />{END_OF_HEAD}{rest}");
    let answer = Answer::page(page).refusing(refusal);
    Some(answer.with_header(header::CONTENT_SECURITY_POLICY, PAGE_POLICY))
}

/// Text that stays text inside an attribute.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn is_person(headers: &HeaderMap) -> bool {
    accepts(headers, header::ACCEPT, "text/html")
}

fn is_for_programs(path: &str) -> bool {
    ["/api", ASSETS, APP, "/cnf/", "/metrics"]
        .iter()
        .any(|start| path.starts_with(start))
}

fn is_page(path: &str) -> bool {
    match path.trim_start_matches('/').split_once('/') {
        None => matches!(path, "/" | "/login" | "/me" | "/admin"),
        Some(("login", page)) => page == "2fa",
        Some(("setup", page)) => matches!(page, "1" | "2" | "3" | "4" | "migrate"),
        Some(("me", page)) => matches!(page, "sign-in" | "sessions" | "appearance"),
        Some(("clients", id)) => id.parse::<u32>().is_ok(),
        Some(("admin", page)) => {
            matches!(page, "general" | "config" | "interface" | "hooks" | "log")
        }
        Some(_) => false,
    }
}

fn file(path: &str) -> Option<&'static File> {
    FILES.iter().find(|file| file.path == path)
}

fn answer(file: &File, headers: &HeaderMap) -> Answer {
    let kind = HeaderValue::from_static(kind_of(file.path));
    let compressed = file.compressed;
    let compressed = compressed.filter(|_| accepts(headers, header::ACCEPT_ENCODING, "br"));
    let answer = match compressed {
        Some(contents) => {
            Answer::file(kind, contents).with_header(header::CONTENT_ENCODING, BROTLI)
        }
        None => Answer::file(kind, file.plain),
    };
    answer.with_header(header::VARY, CHANGES_WITH_COMPRESSION)
}

fn kind_of(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, kind)| kind) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn accepts(headers: &HeaderMap, name: header::HeaderName, wanted: &str) -> bool {
    let lines = headers.get_all(name).iter();
    lines
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(','))
        .any(|choice| {
            let mut parts = choice.split(';').map(str::trim);
            let is_wanted = parts.next().is_some_and(|kind| kind == wanted);
            is_wanted && !parts.any(|quality| matches!(quality, "q=0" | "q=0.0"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_has_a_known_kind() {
        for file in FILES {
            assert_ne!(
                kind_of(file.path),
                "application/octet-stream",
                "{}",
                file.path
            );
        }
    }

    #[test]
    fn explanations_cannot_leave_their_attribute() {
        let refusal = Refusal {
            status: StatusCode::BAD_REQUEST,
            title: "Bad Request".into(),
            message: "\"/><script src='/x'>&".into(),
            retry_after_seconds: Some(5),
            issues: Vec::new(),
        };
        let mut headers = HeaderMap::new();
        headers.insert(header::ACCEPT, HeaderValue::from_static("text/html"));
        let page = |path| super::refusal(&refusal, &Method::GET, path, &headers);
        let shown = format!("{:?}", page("/cnf/1").unwrap());
        assert!(shown.contains("&quot;/&gt;&lt;script src=&#39;/x&#39;&gt;&amp;"));
        assert!(!shown.contains("<script src='/x'>"));
        assert!(page("/api/client").is_none());
        assert!(page("/metrics/json").is_none());
    }

    #[test]
    fn refused_compression_is_not_used() {
        let accepts_brotli = |line: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static(line));
            accepts(&headers, header::ACCEPT_ENCODING, "br")
        };
        assert!(accepts_brotli("gzip, br;q=0.8"));
        assert!(!accepts_brotli("gzip, br;q=0"));
        assert!(!accepts_brotli("brotli"));
    }

    #[test]
    fn only_pages_of_the_interface_are_known() {
        for path in [
            "/",
            "/login/2fa",
            "/setup/migrate",
            "/clients/7",
            "/admin/hooks",
        ] {
            assert!(is_page(path), "{path}");
        }
        for path in [
            "/nowhere",
            "/clients/x",
            "/clients/1/2",
            "/admin/",
            "//login",
        ] {
            assert!(!is_page(path), "{path}");
        }
    }
}
