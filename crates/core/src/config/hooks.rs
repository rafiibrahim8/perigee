use crate::model::Interface;

const OPENING: &str = "{{";
const CLOSING: &str = "}}";

/// Fills in placeholders such as `{{port}}`. Unknown ones stay as written.
pub fn expand_hook(hook: &str, interface: &Interface, ui_port: u16) -> String {
    let hook = hook.replace("\r\n", "\n").replace('\r', "\n");
    let mut expanded = String::with_capacity(hook.len());
    let mut rest = hook.as_str();
    while let Some((before, from_opening)) = split_before(rest, OPENING) {
        expanded.push_str(before);
        if let Some((value, after)) = expand_placeholder(from_opening, interface, ui_port) {
            expanded.push_str(&value);
            rest = after;
        } else {
            let (brace, after) = from_opening.split_at(1);
            expanded.push_str(brace);
            rest = after;
        }
    }
    expanded + rest
}

fn split_before<'a>(text: &'a str, pattern: &str) -> Option<(&'a str, &'a str)> {
    text.find(pattern)
        .and_then(|index| text.split_at_checked(index))
}

fn expand_placeholder<'a>(
    text: &'a str,
    interface: &Interface,
    ui_port: u16,
) -> Option<(String, &'a str)> {
    let text = text.strip_prefix(OPENING)?;
    let name_length = text.find(|character: char| !character.is_ascii_alphanumeric())?;
    let (name, after) = text.split_at_checked(name_length)?;
    let after = after.strip_prefix(CLOSING)?;
    let value = match name {
        "ipv4Cidr" => interface.ipv4_subnet.network().to_string(),
        "ipv6Cidr" => interface.ipv6_subnet.network().to_string(),
        "device" => interface.device.clone(),
        "interface" => interface.name.to_string(),
        "port" => interface.port.to_string(),
        "uiPort" => ui_port.to_string(),
        _ => return None,
    };
    Some((value, after))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::config::tests::interface;

    #[test]
    fn hostile_hooks_do_not_stall_the_server() {
        let started = Instant::now();
        for hook in ["{", "{{a", "{{port}"] {
            let hook = hook.repeat(300_000);
            assert_eq!(expand_hook(&hook, &interface(), 51821), hook);
        }
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
