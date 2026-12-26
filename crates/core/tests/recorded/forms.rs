//! Submits a pool of odd values to every field and compares the answers.

use std::collections::BTreeMap;

use perigee_core::form::{
    AccountSetup, ClientBulk, ClientCreate, ClientPublicKeyChange, ClientQuery, ClientUpdate,
    DefaultsUpdate, FieldName, Form, GeneralUpdate, HooksUpdate, InterfaceUpdate, Issue,
    KeyModeChange, Login, PasswordChange, Profile, ServerSetup, SubnetUpdate, TwoFactorCode,
    TwoFactorRequest,
};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::recording;

type Answer = Result<(), Vec<Issue>>;

#[derive(Deserialize)]
struct Recording {
    english: Value,
    pool: Vec<Submitted>,
    forms: BTreeMap<String, RecordedForm>,
}

/// Without a value, the field is left out.
#[derive(Deserialize)]
struct Submitted {
    #[serde(default, deserialize_with = "present")]
    value: Option<Value>,
}

fn present<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
struct RecordedForm {
    base: Map<String, Value>,
    fields: BTreeMap<String, RecordedField>,
}

#[derive(Deserialize)]
struct RecordedField {
    refused: BTreeMap<String, Vec<usize>>,
}

impl RecordedField {
    fn refusal_of(&self, index: usize) -> Option<&str> {
        let mut messages = self.refused.iter();
        let refusal = messages.find(|(_, indexes)| indexes.contains(&index));
        refusal.map(|(message, _)| message.as_str())
    }
}

fn submit(form: &str, body: &Value) -> Answer {
    fn check<T: Form>(body: &Value) -> Answer {
        T::parse(body).map(|_| ())
    }
    match form {
        "clientCreate" => check::<ClientCreate>(body),
        "clientQuery" => check::<ClientQuery>(body),
        "clientBulk" => check::<ClientBulk>(body),
        "clientPublicKey" => check::<ClientPublicKeyChange>(body),
        "clientKeyMode" => check::<KeyModeChange>(body),
        "clientUpdate" => check::<ClientUpdate>(body),
        "interfaceUpdate" => check::<InterfaceUpdate>(body),
        "protectedInterfaceUpdate" => InterfaceUpdate::parse_with_ipv6(body).map(|_| ()),
        "interfaceCidr" => check::<SubnetUpdate>(body),
        "login" => check::<Login>(body),
        "accountSetup" => check::<AccountSetup>(body),
        "profile" => check::<Profile>(body),
        "passwordChange" => check::<PasswordChange>(body),
        "totpCreate" | "totpDelete" => check::<TwoFactorRequest>(body),
        "verify2fa" => check::<TwoFactorCode>(body),
        "serverSetup" => check::<ServerSetup>(body),
        "clientDefaults" => check::<DefaultsUpdate>(body),
        "general" => check::<GeneralUpdate>(body),
        "hooks" => check::<HooksUpdate>(body),
        _ => panic!("no form is called {form}"),
    }
}

/// Values that wg-easy saves although they break the tunnel or are unsafe in
/// a shell command or configuration file.
fn is_deliberately_refused(field: &str, value: &Value) -> bool {
    let texts: Vec<&str> = match value {
        Value::String(text) => vec![text],
        Value::Array(entries) => entries.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let any = |test: fn(&str) -> bool| texts.iter().any(|text| test(text));
    let is_unusable_number = value
        .as_f64()
        .is_some_and(|number| number < 0.0 || number.fract() != 0.0);
    let is_beyond_counting = value
        .as_f64()
        .is_some_and(|number| number > f64::from(u32::MAX));
    match field {
        "host" => any(|text| text.contains(|letter: char| letter.is_ascii_control())),
        "device" => any(|text| {
            text.len() > 15
                || text.starts_with('-')
                || !text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_.:@+-".contains(&byte))
        }),
        "firewallIps" => any(|text| text == "::1]:80"),
        "sessionTimeout" => is_unusable_number || is_beyond_counting,
        "page" => any(|text| text == "4294967296"),
        "ipv6Address" | "serverEndpoint" => any(|text| text.contains('%')),
        _ => is_unusable_number,
    }
}

#[test]
fn forms_accept_and_refuse_the_same_values() {
    let Recording {
        english,
        pool,
        forms,
    } = recording("forms");
    let mut differences = Vec::new();
    for (form, RecordedForm { base, fields }) in &forms {
        for (field, recorded) in fields {
            for (index, Submitted { value }) in pool.iter().enumerate() {
                let is_query = form == "clientQuery";
                if is_query && value.as_ref().is_some_and(|value| !value.is_string()) {
                    continue;
                }
                let mut body = base.clone();
                body.remove(field);
                body.extend(value.clone().map(|value| (field.clone(), value)));
                let answer = submit(form, &Value::Object(body));
                let difference = match (answer, recorded.refusal_of(index)) {
                    (Ok(()), None) => None,
                    (Ok(()), Some(message)) => Some(format!("accepted, original: {message}")),
                    (Err(_), None) if is_deliberately_refused(field, value.as_ref().unwrap()) => {
                        None
                    }
                    (Err(issues), None) => Some(format!("refused: {issues:?}")),
                    (Err(issues), Some(message)) => unexplained_message(&issues, message, &english),
                };
                differences
                    .extend(difference.map(|text| format!("{form}.{field} {value:?}: {text}")));
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} differ:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

/// The original repeats itself for one value and has untranslated messages.
/// Ours must be one of its messages whenever that one was translated.
fn unexplained_message(issues: &[Issue], original: &str, english: &Value) -> Option<String> {
    const UNTRANSLATED: [&str; 4] = [
        "Invalid input",
        "Invalid option",
        "Too ",
        "Invalid discriminator",
    ];
    let is_untranslated = UNTRANSLATED.iter().any(|start| original.starts_with(start));
    if is_untranslated {
        return None;
    }
    let ours = issues.iter().map(|issue| translate(issue, english));
    let without_index = original.replace(".0 is required", " is required");
    let unknown: Vec<_> = ours
        .filter(|message| !without_index.split("; ").any(|theirs| theirs == message))
        .filter(|message| !is_clearer_than_the_original(message))
        .collect();
    (!unknown.is_empty()).then(|| format!("says {unknown:?}, original: {original}"))
}

fn is_clearer_than_the_original(message: &str) -> bool {
    [
        "must be a valid number",
        "must be at least 0",
        "expiresAt is required",
    ]
    .iter()
    .any(|ending| message.ends_with(ending))
}

fn translate(issue: &Issue, english: &Value) -> String {
    let lookup = |key: &str| {
        let path = key.trim_start_matches("validation").replace('.', "/");
        let text = english.pointer(&path).and_then(Value::as_str);
        text.unwrap_or_else(|| panic!("{key} has no translation"))
            .to_owned()
    };
    let message = issue.message();
    let field = match message.field {
        FieldName::AsSubmitted(name) => name,
        FieldName::Translated(key) => lookup(key),
    };
    let limit = message
        .limit
        .map_or(String::new(), |limit| limit.to_string());
    lookup(message.key)
        .replace("{field}", &field)
        .replace("{min}", &limit)
        .replace("{max}", &limit)
}
