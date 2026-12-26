use axum::http::HeaderValue;
use percent_encoding::utf8_percent_encode;
use perigee_core::model::Client;
use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

use super::encoding::COMPONENT;
use crate::failure::Failure;

const LONGEST_NAME: usize = 32;

/// Tells the browser to save the client's configuration as a file. The plain
/// name also works as the name of a tunnel on Linux.
pub fn attachment(client: &Client) -> Result<HeaderValue, Failure> {
    let is_template = client.private_key.is_none();
    let ending = if is_template {
        ".template.conf"
    } else {
        ".conf"
    };
    let plain = clean(client.name.chars(), |letter| letter.is_ascii_alphanumeric());
    let original = clean(client.name.nfc(), is_letter_or_digit);

    let readable = match original.as_str() {
        "" => String::new(),
        name if name == plain => String::new(),
        name => {
            let name = format!("{name}{ending}");
            let name = utf8_percent_encode(&name, COMPONENT);
            format!("; filename*=UTF-8''{name}")
        }
    };
    let plain = if plain.is_empty() {
        client.id.0.to_string()
    } else {
        plain
    };
    let value = format!("attachment; filename=\"{plain}{ending}\"{readable}");
    HeaderValue::from_str(&value).map_err(Failure::internal)
}

fn is_letter_or_digit(letter: char) -> bool {
    matches!(
        letter.general_category_group(),
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Mark | GeneralCategoryGroup::Number
    )
}

/// Writes one dash for everything that does not belong in a file name.
fn clean(name: impl Iterator<Item = char>, is_allowed: impl Fn(char) -> bool) -> String {
    let mut clean = String::new();
    for letter in name {
        let is_kept = is_allowed(letter) || matches!(letter, '_' | '=' | '+' | '.');
        if is_kept {
            clean.push(letter);
        } else if !clean.ends_with('-') {
            clean.push('-');
        }
    }
    let clean = clean.strip_suffix('-').unwrap_or(&clean);
    clean.chars().take(LONGEST_NAME).collect()
}

#[cfg(test)]
mod tests {
    use perigee_core::{
        model::{ClientId, Hooks, PeerObfuscation},
        number::Number,
        permission::UserId,
        secret::Secret,
    };

    use super::*;

    fn header(name: &str, private_key: Option<Secret>) -> String {
        let client = Client {
            id: ClientId(4),
            owner: UserId(1),
            name: name.to_owned(),
            enabled: true,
            ipv4_address: String::new(),
            ipv6_address: String::new(),
            private_key,
            public_key: String::new(),
            pre_shared_key: None,
            expires_at: None,
            allowed_ips: None,
            dns: None,
            server_allowed_ips: Vec::new(),
            firewall_ips: None,
            server_endpoint: None,
            persistent_keepalive: Number::from(0_u32),
            mtu: None,
            obfuscation: PeerObfuscation::default(),
            hooks: Hooks::default(),
        };
        let header = attachment(&client).unwrap();
        header.to_str().unwrap().to_owned()
    }

    /// The cases of wg-easy's own tests.
    #[test]
    fn names_are_the_same_as_in_wg_easy() {
        let encoded = |name: &str| utf8_percent_encode(name, COMPONENT).to_string();
        for (name, plain, readable) in [
            ("My Laptop", "My-Laptop", None),
            (
                "김수형의 MacBook Air",
                "-MacBook-Air",
                Some("김수형의-MacBook-Air"),
            ),
            ("아이폰", "4", Some("아이폰")),
            ("a/b\"c\\d", "a-b-c-d", None),
            ("집/\"회사\"", "4", Some("집-회사")),
            ("🙂🙂", "4", None),
            ("a--b--", "a-b", None),
            ("\u{1112}\u{1161}\u{11ab}", "4", Some("한")),
        ] {
            let readable = readable.map_or_else(String::new, |readable| {
                format!("; filename*=UTF-8''{}.conf", encoded(readable))
            });
            let expected = format!("attachment; filename=\"{plain}.conf\"{readable}");
            assert_eq!(header(name, Some(Secret::new("key"))), expected, "{name}");
        }
    }

    #[test]
    fn long_names_are_cut_between_letters() {
        let header = header(&"가".repeat(40), Some(Secret::new("key")));
        let name = utf8_percent_encode(&"가".repeat(32), COMPONENT).to_string();
        assert!(header.ends_with(&format!("''{name}.conf")));
    }

    #[test]
    fn templates_say_so() {
        let expected = "attachment; filename=\"Router.template.conf\"";
        assert_eq!(header("Router", None), expected);
    }

    #[test]
    fn a_name_cannot_add_headers() {
        let header = header("a\r\nSet-Cookie: x=y;\"", Some(Secret::new("key")));
        assert_eq!(header, "attachment; filename=\"a-Set-Cookie-x=y.conf\"");
    }
}
