use std::{fmt, str::FromStr};

use thiserror::Error;

const LONGEST_LINUX_NAME: usize = 15;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("Invalid interface name: {0:?}")]
pub struct InvalidInterfaceName(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InterfaceName(String);

impl InterfaceName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for InterfaceName {
    fn default() -> Self {
        Self("wg0".to_owned())
    }
}

impl FromStr for InterfaceName {
    type Err = InvalidInterfaceName;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"_=+.-".contains(&byte);
        let has_valid_length = (1..=LONGEST_LINUX_NAME).contains(&text.len());
        // Linux refuses these two, because interfaces are also directories.
        let is_path = matches!(text, "." | "..");
        let is_command_option = text.starts_with('-');
        // For `iptables`, this would concern all interfaces that begin like it.
        let is_pattern = text.ends_with('+');
        let is_misleading = is_path || is_command_option || is_pattern;
        if has_valid_length && !is_misleading && text.bytes().all(is_allowed) {
            Ok(Self(text.to_owned()))
        } else {
            Err(InvalidInterfaceName(text.to_owned()))
        }
    }
}

/// The name of any network device. Hooks put it into shell commands, so it may
/// only hold characters that mean nothing to a shell.
pub fn is_device_name(text: &str) -> bool {
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"_.:@+-".contains(&byte);
    let has_valid_length = (1..=LONGEST_LINUX_NAME).contains(&text.len());
    has_valid_length && !text.starts_with('-') && text.bytes().all(is_allowed)
}

impl fmt::Display for InterfaceName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_names_that_linux_and_the_config_file_allow() {
        for name in ["wg0", "a", "home_vpn=+.-1", "fifteen-chars-x"] {
            assert_eq!(name.parse::<InterfaceName>().unwrap().as_str(), name);
        }
    }

    #[test]
    fn rejects_paths_shell_syntax_and_long_names() {
        for name in [
            "",
            ".",
            "..",
            "../wg0",
            "-wg0",
            "wg+",
            "wg0;reboot",
            "wg 0",
            "wg0\n",
            "sixteen-chars-xx",
            "wgé",
        ] {
            assert!(name.parse::<InterfaceName>().is_err(), "{name:?}");
        }
    }
}
