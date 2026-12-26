use std::net::IpAddr;

use axum::http::{HeaderMap, HeaderName, Method, StatusCode, Uri, header};
use jiff::Timestamp;
use perigee_core::{
    form::{Form, Issue},
    secret::Secret,
};
use serde_json::{Map, Value};

use super::{
    cookie::Cookie,
    language::Language,
    visitor::{Proxies, Site, comes_from_this_site},
};
use crate::{
    failure::{Failure, explain_form, refuse},
    panel::Panel,
    security::throttle::{Subject, Target},
};

/// A complete request, as it arrived.
#[derive(Debug)]
pub struct Request {
    pub method: Method,
    pub address: Uri,
    pub headers: HeaderMap,
    /// The variable parts of the path.
    pub path_values: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub peer: IpAddr,
}

/// One request while it is being answered.
pub struct Call<'a> {
    pub panel: &'a Panel,
    pub request: &'a Request,
    pub now: Timestamp,
    pub site: Site,
    pub visitor: IpAddr,
}

impl<'a> Call<'a> {
    pub fn new(panel: &'a Panel, request: &'a Request) -> Self {
        let settings = &panel.settings;
        let proxies = Proxies(&settings.trusted_proxies);
        if proxies.is_unknown(request.peer, &request.headers) {
            panel.warn_about_proxy(request.peer);
        }
        Self {
            panel,
            request,
            now: panel.now(),
            site: proxies.site(request.peer, &request.headers, !settings.insecure),
            visitor: proxies.visitor(request.peer, &request.headers),
        }
    }

    pub fn ensure_same_site(&self) -> Result<(), Failure> {
        let is_harmless = self.request.method.is_safe();
        let is_strict = !self.panel.settings.trusted_proxies.is_empty();
        if is_harmless || comes_from_this_site(&self.request.headers, &self.site, is_strict) {
            Ok(())
        } else {
            Err(refuse(StatusCode::FORBIDDEN, "Invalid request origin"))
        }
    }

    /// For the few links that prepare a change. Browsers say where a visitor
    /// comes from, unless the connection is not encrypted.
    pub fn ensure_opened_from_our_pages(&self) -> Result<(), Failure> {
        match self.header(HeaderName::from_static("sec-fetch-site")) {
            None | Some("same-origin") => Ok(()),
            Some(_) => Err(refuse(StatusCode::FORBIDDEN, "Invalid request origin")),
        }
    }

    pub fn body<F: Form>(&self) -> Result<F, Failure> {
        self.body_with(F::parse)
    }

    pub fn body_with<F>(
        &self,
        parse: impl FnOnce(&Value) -> Result<F, Vec<Issue>>,
    ) -> Result<F, Failure> {
        self.ensure_json()?;
        // Text that is not JSON is reported like any other unusable value.
        let value = serde_json::from_slice(&self.request.body).unwrap_or(Value::Null);
        self.explained(parse(&value))
    }

    pub fn query<F: Form>(&self) -> Result<F, Failure> {
        self.explained(F::parse(&Value::Object(self.query_values())))
    }

    pub fn path<F: Form>(&self) -> Result<F, Failure> {
        let values = self.request.path_values.iter();
        let values = values.map(|(name, value)| (name.clone(), Value::from(value.as_str())));
        self.explained(F::parse(&Value::Object(values.collect())))
    }

    pub fn path_value(&self, name: &str) -> &str {
        let mut values = self.request.path_values.iter();
        let value = values.find(|(known, _)| known == name);
        value.map_or("", |(_, value)| value)
    }

    pub fn query_value(&self, name: &str) -> Option<String> {
        self.query_pairs()
            .find_map(|(known, value)| (known == name).then_some(value))
    }

    pub fn cookie(&self, cookie: Cookie) -> Option<Secret> {
        cookie.read(&self.request.headers, self.panel.settings.insecure)
    }

    pub fn header(&self, name: header::HeaderName) -> Option<&str> {
        self.request.headers.get(name)?.to_str().ok()
    }

    pub fn visitor_as_subject(&self, target: Target) -> Subject {
        Subject::address(target, self.visitor)
    }

    /// The address as the visitor sees it, for error messages.
    pub fn address(&self) -> String {
        let path = self.request.address.path_and_query();
        let path = path.map_or("/", |path| path.as_str());
        format!("{}{path}", self.site.origin())
    }

    /// Other websites can only send JSON after asking first, and we never agree.
    fn ensure_json(&self) -> Result<(), Failure> {
        let kind = self.header(header::CONTENT_TYPE);
        let kind = kind.and_then(|kind| kind.split(';').next());
        let is_json = kind.is_none_or(|kind| kind.trim().eq_ignore_ascii_case("application/json"));
        if is_json || self.request.body.is_empty() {
            Ok(())
        } else {
            Err(refuse(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "The content type must be application/json",
            ))
        }
    }

    fn explained<F>(&self, form: Result<F, Vec<Issue>>) -> Result<F, Failure> {
        form.map_err(|issues| {
            let chosen = self.query_value("locale");
            let language = Language::of_visitor(chosen.as_deref(), &self.request.headers);
            explain_form(language.explain(&issues))
        })
    }

    /// A name that appears twice becomes a list, which no form accepts.
    fn query_values(&self) -> Map<String, Value> {
        let mut values = Map::new();
        for (name, value) in self.query_pairs() {
            match values.get_mut(&name) {
                None => _ = values.insert(name, value.into()),
                Some(Value::Array(list)) => list.push(value.into()),
                Some(first) => *first = Value::Array(vec![first.take(), value.into()]),
            }
        }
        values
    }

    fn query_pairs(&self) -> impl Iterator<Item = (String, String)> {
        let query = self.request.address.query().unwrap_or_default();
        form_urlencoded::parse(query.as_bytes()).into_owned()
    }
}
