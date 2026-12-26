use axum::{
    body::{Body, Bytes},
    http::{HeaderName, HeaderValue, Response, StatusCode, header},
};
use perigee_core::secret::Secret;
use serde::Serialize;
use serde_json::json;

use crate::failure::{Correction, Failure, Refusal};

const JSON: HeaderValue = HeaderValue::from_static("application/json");
const HTML: HeaderValue = HeaderValue::from_static("text/html; charset=utf-8");
const PLAIN_TEXT: HeaderValue = HeaderValue::from_static("text/plain");
const SVG: HeaderValue = HeaderValue::from_static("image/svg+xml");
const FILE: HeaderValue = HeaderValue::from_static("application/octet-stream");

/// Answers of the API hold data, never pages. If a browser shows one anyway,
/// nothing in it runs, and no other website can embed it.
const PROTECTION: [(HeaderName, HeaderValue); 6] = [
    (
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
    ),
    (
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    ),
    (header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")),
    (
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    ),
    (
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    ),
    (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
];

/// What wg-easy sends, and which fields of a form need another value.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Explanation<'a> {
    error: bool,
    url: &'a str,
    status_code: u16,
    status_message: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    issues: &'a [Correction],
}

#[derive(Debug)]
pub struct Answer {
    status: StatusCode,
    headers: Vec<(HeaderName, HeaderValue)>,
    body: Bytes,
}

impl Answer {
    /// One of our own files.
    pub fn file(content_type: HeaderValue, contents: &'static [u8]) -> Self {
        Self::new(content_type, Bytes::from_static(contents))
    }

    pub fn page(contents: String) -> Self {
        Self::new(HTML, contents.into_bytes())
    }

    pub fn json(value: &impl Serialize) -> Result<Self, Failure> {
        let body = serde_json::to_vec(value).map_err(Failure::internal)?;
        Ok(Self::new(JSON, body))
    }

    pub fn success() -> Result<Self, Failure> {
        Self::json(&json!({ "success": true }))
    }

    pub fn plain_text(text: String) -> Self {
        Self::new(PLAIN_TEXT, text.into_bytes())
    }

    pub fn svg(image: &Secret) -> Self {
        Self::new(SVG, image.expose().as_bytes().to_vec())
    }

    pub fn download(contents: &Secret, disposition: HeaderValue) -> Self {
        Self::new(FILE, contents.expose().as_bytes().to_vec())
            .with_header(header::CONTENT_DISPOSITION, disposition)
    }

    pub fn redirect(address: &str) -> Result<Self, Failure> {
        let address = HeaderValue::from_str(address).map_err(Failure::internal)?;
        Ok(Self {
            status: StatusCode::FOUND,
            headers: vec![(header::LOCATION, address)],
            body: Bytes::new(),
        })
    }

    /// `address` is where the visitor asked, which wg-easy repeats.
    pub fn refusal(refusal: &Refusal, address: &str) -> Self {
        let explanation = Explanation {
            error: true,
            url: address,
            status_code: refusal.status.as_u16(),
            status_message: &refusal.title,
            message: &refusal.message,
            issues: &refusal.issues,
        };
        let body = serde_json::to_vec(&explanation).unwrap_or_default();
        Self::new(JSON, body).refusing(refusal)
    }

    /// Says the same as the refusal to browsers, whatever the body looks like.
    #[must_use]
    pub fn refusing(self, refusal: &Refusal) -> Self {
        let answer = self.with_status(refusal.status);
        match refusal.retry_after_seconds {
            Some(seconds) => answer.with_header(header::RETRY_AFTER, seconds.into()),
            None => answer,
        }
    }

    #[must_use]
    pub fn with_status(self, status: StatusCode) -> Self {
        Self { status, ..self }
    }

    #[must_use]
    pub fn with_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.headers.push((name, value));
        self
    }

    #[must_use]
    pub fn with_cookies(self, cookies: impl IntoIterator<Item = HeaderValue>) -> Self {
        let add = |answer: Self, cookie| answer.with_header(header::SET_COOKIE, cookie);
        cookies.into_iter().fold(self, add)
    }

    fn new(content_type: HeaderValue, body: impl Into<Bytes>) -> Self {
        Self {
            status: StatusCode::OK,
            headers: vec![(header::CONTENT_TYPE, content_type)],
            body: body.into(),
        }
    }
}

impl From<Answer> for Response<Body> {
    fn from(answer: Answer) -> Self {
        let mut response = Response::new(Body::from(answer.body));
        *response.status_mut() = answer.status;
        let headers = response.headers_mut();
        headers.extend(PROTECTION);
        for (name, _) in &answer.headers {
            headers.remove(name);
        }
        for (name, value) in answer.headers {
            headers.append(name, value);
        }
        response
    }
}
