//! Explains problems with a form in the visitor's language.

use std::{
    collections::{BTreeMap, HashMap},
    sync::LazyLock,
};

use axum::http::{HeaderMap, header};
use perigee_core::form::{FieldName, Issue};

use crate::failure::Correction;

const DEFAULT: &str = "en";
const COOKIE: &str = "i18n_redirected=";
/// More than anyone speaks. Visitors may send thousands.
const MOST_WISHES: usize = 20;

const FILES: [(&str, &str); 28] = [
    ("az", include_str!("../../locales/az.json")),
    ("bg", include_str!("../../locales/bg.json")),
    ("bn", include_str!("../../locales/bn.json")),
    ("cs", include_str!("../../locales/cs.json")),
    ("de", include_str!("../../locales/de.json")),
    ("en", include_str!("../../locales/en.json")),
    ("es", include_str!("../../locales/es.json")),
    ("fr", include_str!("../../locales/fr.json")),
    ("gl", include_str!("../../locales/gl.json")),
    ("hi", include_str!("../../locales/hi.json")),
    ("hu", include_str!("../../locales/hu.json")),
    ("id", include_str!("../../locales/id.json")),
    ("it", include_str!("../../locales/it.json")),
    ("ja", include_str!("../../locales/ja.json")),
    ("ko", include_str!("../../locales/ko.json")),
    ("nb", include_str!("../../locales/nb.json")),
    ("nl", include_str!("../../locales/nl.json")),
    ("pl", include_str!("../../locales/pl.json")),
    ("pt-BR", include_str!("../../locales/pt-BR.json")),
    ("pt-PT", include_str!("../../locales/pt-PT.json")),
    ("ru", include_str!("../../locales/ru.json")),
    ("sv", include_str!("../../locales/sv.json")),
    ("tr", include_str!("../../locales/tr.json")),
    ("uk", include_str!("../../locales/uk.json")),
    ("vi", include_str!("../../locales/vi.json")),
    ("zh-CN", include_str!("../../locales/zh-CN.json")),
    ("zh-HK", include_str!("../../locales/zh-HK.json")),
    ("zh-TW", include_str!("../../locales/zh-TW.json")),
];

type Texts = HashMap<String, String>;

static LANGUAGES: LazyLock<BTreeMap<&str, Texts>> = LazyLock::new(|| {
    let read = |(code, file): (&'static str, &str)| {
        let texts = serde_json::from_str(file).ok()?;
        Some((code, texts))
    };
    FILES.into_iter().filter_map(read).collect()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language(&'static str);

impl Language {
    /// Prefers the choice in the address, then the saved one, then what the
    /// browser asks for.
    pub fn of_visitor(query: Option<&str>, headers: &HeaderMap) -> Self {
        let texts = |name| {
            let values = headers.get_all(name).iter();
            values.filter_map(|value| value.to_str().ok())
        };
        let cookies = texts(header::COOKIE)
            .flat_map(|line| line.split(';'))
            .filter_map(|cookie| cookie.trim().strip_prefix(COOKIE))
            .take(MOST_WISHES);
        let accepted = texts(header::ACCEPT_LANGUAGE)
            .flat_map(|list| list.split(','))
            .take(MOST_WISHES);
        query
            .into_iter()
            .chain(cookies)
            .chain(by_preference(accepted))
            .find_map(Self::named)
            .unwrap_or(Self(DEFAULT))
    }

    /// Finds `de` for `de-AT`, and `pt-BR` for `pt`.
    fn named(tag: &str) -> Option<Self> {
        let codes = || FILES.iter().map(|(code, _)| *code);
        let wanted = primary(tag);
        codes()
            .find(|code| code.eq_ignore_ascii_case(tag))
            .or_else(|| codes().find(|code| primary(code).eq_ignore_ascii_case(wanted)))
            .map(Self)
    }

    pub fn explain(self, issues: &[Issue]) -> Vec<Correction> {
        let corrections = issues.iter().map(|issue| Correction {
            field: issue.field.clone(),
            message: self.sentence(issue),
        });
        corrections.collect()
    }

    fn sentence(self, issue: &Issue) -> String {
        let message = issue.message();
        let field = match message.field {
            FieldName::AsSubmitted(name) => name,
            FieldName::Translated(key) => self.text(key).to_owned(),
        };
        let limit = message
            .limit
            .map_or_else(String::new, |limit| limit.to_string());
        // The field comes last, so its text is never searched for a limit.
        self.text(message.key)
            .replace("{min}", &limit)
            .replace("{max}", &limit)
            .replace("{field}", &field)
    }

    fn text(self, key: &'static str) -> &'static str {
        [self.0, DEFAULT]
            .into_iter()
            .find_map(|code| LANGUAGES.get(code)?.get(key))
            .map_or(key, String::as_str)
    }
}

/// `pt` for `pt-BR`.
fn primary(tag: &str) -> &str {
    tag.split('-').next().unwrap_or_default()
}

fn by_preference<'a>(entries: impl Iterator<Item = &'a str>) -> impl Iterator<Item = &'a str> {
    let mut choices: Vec<(&str, f32)> = entries
        .map(|entry| {
            let (tag, quality) = entry.split_once(";q=").unwrap_or((entry, "1"));
            (tag.trim(), quality.trim().parse().unwrap_or(0.0))
        })
        .filter(|(_, quality)| *quality > 0.0)
        .collect();
    choices.sort_by(|(_, first), (_, second)| second.total_cmp(first));
    choices.into_iter().map(|(tag, _)| tag)
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;
    use perigee_core::form::{Form, Login, Profile};
    use serde_json::json;

    use super::*;

    fn language(query: Option<&str>, cookie: &str, accept: &str) -> &'static str {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, HeaderValue::from_str(cookie).unwrap());
        headers.insert(
            header::ACCEPT_LANGUAGE,
            HeaderValue::from_str(accept).unwrap(),
        );
        Language::of_visitor(query, &headers).0
    }

    #[test]
    fn every_language_can_be_read() {
        assert_eq!(LANGUAGES.len(), FILES.len());
        assert!(LANGUAGES.values().all(|texts| !texts.is_empty()));
    }

    #[test]
    fn the_most_deliberate_choice_wins() {
        let cookie = "theme=dark; i18n_redirected=fr";
        assert_eq!(language(Some("de"), cookie, "it"), "de");
        assert_eq!(language(None, cookie, "it"), "fr");
        assert_eq!(language(None, "", "xx, it;q=0.5, es;q=0.9"), "es");
        assert_eq!(language(None, "", "de-AT"), "de");
        assert_eq!(language(None, "", "zh-tw"), "zh-TW");
        assert_eq!(language(None, "", "*, xx, de;q=0"), "en");
    }

    #[test]
    fn only_the_first_wishes_are_heard() {
        let others = "xx,".repeat(MOST_WISHES - 1);
        assert_eq!(language(None, "", &format!("{others}de")), "de");
        assert_eq!(language(None, "", &format!("{others}xx,de")), "en");
        let others = "i18n_redirected=xx;".repeat(MOST_WISHES);
        let cookies = format!("{others}i18n_redirected=fr");
        assert_eq!(language(None, &cookies, "it"), "it");
    }

    #[test]
    fn problems_are_explained_in_that_language() {
        let body = json!({ "username": "someone", "password": "short" });
        let issues = Login::parse(&body).unwrap_err();
        let explain = |language| {
            let corrections = Language(language).explain(&issues).into_iter();
            let corrections = corrections.map(|issue| (issue.field, issue.message));
            corrections.collect::<Vec<_>>()
        };
        let english = [
            ("password", "Password must be at least 12 Character"),
            ("remember", "remember is required"),
        ];
        let english = english.map(|(field, message)| (field.to_owned(), message.to_owned()));
        assert_eq!(explain("en"), english);
        assert_ne!(explain("de"), english);
    }

    #[test]
    fn missing_translations_are_shown_in_english() {
        let body = json!({ "name": "Someone", "email": "nobody" });
        let issues = Profile::parse(&body).unwrap_err();
        for (code, _) in FILES {
            for Correction { message, .. } in Language(code).explain(&issues) {
                assert!(!message.contains("validation."), "{code}: {message}");
            }
        }
    }
}
