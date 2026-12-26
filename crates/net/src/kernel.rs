use std::{fs, path::Path};

use perigee_core::config::Protocol;

use crate::{TunnelError, link::Link, wireguard::WireGuard};

const MODULE: &str = "/amneziawg.ko";

/// Whether the kernel can carry the traffic of a tunnel. An error means that
/// nobody could find out.
pub fn supports(protocol: Protocol) -> Result<bool, TunnelError> {
    Link::is_supported(WireGuard::from(protocol).link_kind)
}

/// Whether the kernel of this computer has the `AmneziaWG` module, loaded or
/// ready to be loaded.
pub fn has_module_for_amneziawg() -> bool {
    Path::new("/sys/module/amneziawg").exists() || is_installed().unwrap_or(false)
}

fn is_installed() -> std::io::Result<bool> {
    let release = fs::read_to_string("/proc/sys/kernel/osrelease")?;
    let modules = Path::new("/lib/modules").join(release.trim());
    let modules = fs::read_to_string(modules.join("modules.dep"))?;
    Ok(lists_module(&modules))
}

/// Each line starts with a file, which may be compressed, and a colon.
fn lists_module(modules: &str) -> bool {
    modules
        .lines()
        .filter_map(|line| line.split(':').next())
        .any(|file| file.contains(MODULE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_module_is_found_by_its_own_line() {
        assert!(lists_module(
            "kernel/a.ko:\nupdates/dkms/amneziawg.ko.zst: kernel/a.ko\n"
        ));
        assert!(!lists_module("kernel/net/wireguard.ko: kernel/a.ko\n"));
        assert!(!lists_module("other.ko: updates/amneziawg.ko\n"));
    }
}
