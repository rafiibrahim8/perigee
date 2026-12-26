/// The setting for WireGuard's routes, as written in the configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutingTable {
    Auto,
    Off,
    Id(u32),
}

impl RoutingTable {
    pub fn parse(setting: &str) -> Option<Self> {
        match setting {
            "auto" => Some(Self::Auto),
            "off" => Some(Self::Off),
            _ => parse_id(setting).map(Self::Id),
        }
    }
}

/// `ip route` reads a leading zero as octal, so the same text must mean the
/// same table here.
fn parse_id(text: &str) -> Option<u32> {
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let radix = if text.starts_with('0') { 8 } else { 10 };
    u32::from_str_radix(text, radix).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_keywords_decimal_and_octal_ids() {
        for (setting, expected) in [
            ("auto", RoutingTable::Auto),
            ("off", RoutingTable::Off),
            ("0", RoutingTable::Id(0)),
            ("254", RoutingTable::Id(254)),
            ("0100", RoutingTable::Id(64)),
            ("4294967295", RoutingTable::Id(u32::MAX)),
        ] {
            assert_eq!(RoutingTable::parse(setting), Some(expected), "{setting}");
        }
    }

    #[test]
    fn rejects_everything_else() {
        for setting in [
            "",
            "08",
            "-1",
            "+1",
            "1.5",
            "main",
            "0x10",
            "4294967296",
            " 1",
        ] {
            assert_eq!(RoutingTable::parse(setting), None, "{setting:?}");
        }
    }
}
