use jiff::SignedDuration;
use perigee_core::config::Protocol;
use serde_json::Value;

use crate::{failure::Failure, http::call::Call, outside::web::Question, panel::Panel};

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
pub const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

const RELEASES_CHANGE_AFTER: SignedDuration = SignedDuration::from_hours(1);
pub const PAUSE_AFTER_FAILURE: SignedDuration = SignedDuration::from_mins(10);
const ADDRESSES_CHANGE_AFTER: SignedDuration = SignedDuration::from_mins(15);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub changelog: String,
}

#[derive(Debug)]
pub struct Information {
    pub latest_release: Release,
    pub update_is_available: bool,
    pub uses_amneziawg: bool,
    pub firewall_is_enabled: bool,
}

/// An address under which clients may reach this server.
#[derive(Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub value: String,
    pub label: String,
}

pub fn information(call: &Call) -> Result<Information, Failure> {
    let interface = call.panel.read(|tables| tables.interfaces().get())?;
    let latest_release = latest_known_release(call);
    Ok(Information {
        update_is_available: is_newer(&latest_release.version, VERSION),
        latest_release,
        uses_amneziawg: call.panel.settings.protocol == Protocol::AmneziaWg,
        firewall_is_enabled: interface.firewall_enabled,
    })
}

/// Nobody waits for GitHub, because every page needs this answer first.
fn latest_known_release(call: &Call) -> Release {
    let panel = call.panel;
    if panel.settings.checks_for_updates && panel.latest_release.is_time_to_ask(call.now) {
        panel.wants_release.notify_one();
    }
    panel.latest_release.latest().unwrap_or_else(|| Release {
        version: VERSION.to_owned(),
        changelog: String::new(),
    })
}

impl Panel {
    /// Only asks if the last answer is old enough.
    pub fn look_for_release(&self) {
        let Some(project) = REPOSITORY.strip_prefix("https://github.com/") else {
            return;
        };
        self.latest_release.get(self.now(), || {
            let address = format!("https://api.github.com/repos/{project}/releases/latest");
            let answer = self.web.ask(&Question::about(address));
            let release = answer.ok().as_ref().and_then(release_from)?;
            Some((release, RELEASES_CHANGE_AFTER))
        });
    }
}

/// The first paragraph of the notes is a summary.
fn release_from(answer: &Value) -> Option<Release> {
    let version = answer.get("tag_name")?.as_str()?;
    numbers(version)?;
    let notes = answer.get("body").and_then(Value::as_str);
    let notes = notes.unwrap_or_default().replace("\r\n", "\n");
    let summary = notes.split("\n\n").next();
    Some(Release {
        version: version.to_owned(),
        changelog: summary.unwrap_or_default().to_owned(),
    })
}

fn is_newer(version: &str, than: &str) -> bool {
    match (numbers(version), numbers(than)) {
        (Some(version), Some(than)) => version > than,
        _ => false,
    }
}

fn numbers(version: &str) -> Option<[u64; 3]> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let numbers: Option<Vec<u64>> = version.split('.').map(|part| part.parse().ok()).collect();
    numbers?.try_into().ok()
}

pub fn suggested_hosts(call: &Call) -> Vec<Suggestion> {
    let suggest = |value: String, label: String| Suggestion { value, label };
    let public = call.panel.public_addresses.get(call.now, || {
        Some((call.panel.names.public_addresses(), ADDRESSES_CHANGE_AFTER))
    });
    let public = public.unwrap_or_default();
    let ipv4 = public.ipv4.map(|address| address.to_string());
    let ipv6 = public.ipv6.map(|address| format!("[{address}]"));
    let names = public.names.into_iter();
    let public = [
        ipv4.map(|value| suggest(value, "IPv4 - Public".to_owned())),
        ipv6.map(|value| suggest(value, "IPv6 - Public".to_owned())),
    ];
    let names = names.map(|value| suggest(value, "Hostname - Public".to_owned()));
    let local = call.panel.tunnel.local_addresses().into_iter();
    let local = local.map(|local| {
        let device = &local.device;
        match local.address {
            std::net::IpAddr::V4(address) => {
                suggest(address.to_string(), format!("IPv4 - {device}"))
            }
            std::net::IpAddr::V6(address) => {
                suggest(format!("[{address}]"), format!("IPv6 - {device}"))
            }
        }
    });
    public
        .into_iter()
        .flatten()
        .chain(names)
        .chain(local)
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn versions_compare_by_number() {
        for (version, than, expected) in [
            ("v15.10.0", "v15.9.9", true),
            ("v15.9.9", "v15.10.0", false),
            ("v1.0.0", "v1.0.0", false),
            ("v2.0.0-beta", "v1.0.0", false),
            ("", "v1.0.0", false),
        ] {
            assert_eq!(is_newer(version, than), expected, "{version} {than}");
        }
    }

    #[test]
    fn only_the_summary_of_a_release_is_kept() {
        // Written on the website or by a program.
        for notes in ["Summary\r\n\r\nDetails", "Summary\n\nDetails"] {
            let answer = json!({ "tag_name": "v2.0.0", "body": notes });
            let release = release_from(&answer).unwrap();
            assert_eq!(
                (&*release.version, &*release.changelog),
                ("v2.0.0", "Summary")
            );
        }
        assert_eq!(release_from(&json!({ "tag_name": "<b>" })), None);
        assert_eq!(release_from(&json!([])), None);
    }
}
