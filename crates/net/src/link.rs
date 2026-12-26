use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use perigee_core::interface_name::InterfaceName;
use rustix::{
    fd::OwnedFd,
    io::Errno,
    net::{
        AddressFamily, SocketType,
        netdevice::{index_to_name, name_to_index},
        socket,
    },
};

use crate::{
    TunnelError,
    ip::{ip, is_unsupported},
    program::ProgramError,
};

const LOWEST_OWN_INDEX: u32 = 1 << 30;
const DEVICE_FOR_DRIVERS: &str = "/dev/net/tun";

/// A network interface that this program made, and nobody else's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    name: InterfaceName,
    /// Linux numbers interfaces, so a later one with the same name differs.
    /// Interfaces for a driver get another number, but names that contain ours.
    index: u32,
}

impl Link {
    /// Chooses the number of an interface before it exists. Whoever knows the
    /// number can recognise it later, even if this program is killed meanwhile.
    pub fn plan(name: &InterfaceName) -> Result<Self, TunnelError> {
        if index_of(name.as_str())?.is_some() {
            return Err(TunnelError::NameTaken(format!(
                "Interface {name} already exists and was not made by this program. Stop \
                 whatever uses it, or remove it."
            )));
        }
        let index = random_index().map_err(|error| {
            TunnelError::Failed(format!("Could not choose an interface number: {error}"))
        })?;
        Ok(Self::known(name.clone(), index))
    }

    pub fn known(name: InterfaceName, index: u32) -> Self {
        Self { name, index }
    }

    /// Finds out whether the kernel has this kind of interface, by making one
    /// for a moment. The kernel loads what it needs for that.
    pub fn is_supported(kind: &str) -> Result<bool, TunnelError> {
        let index = random_index().map_err(|error| {
            TunnelError::Failed(format!("Could not choose an interface number: {error}"))
        })?;
        let name = format!("wgp{index:x}");
        let added = ip(&["link", "add", "dev", &name, "type", kind]);
        if let Err(ProgramError::Failed { complaint, .. }) = &added
            && is_unknown_kind(complaint)
        {
            return Ok(false);
        }
        // Also after other errors, because it may exist nevertheless.
        let delete = || ip(&["link", "delete", "dev", &name]);
        let deleted = delete().or_else(|_| delete());
        added?;
        deleted?;
        Ok(true)
    }

    pub fn create(&self, kind: &str) -> Result<(), TunnelError> {
        let (name, index) = (self.name.as_str(), self.index.to_string());
        Ok(ip(&[
            "link", "add", "dev", name, "index", &index, "type", kind,
        ])?)
    }

    /// Gets its public name last, when it can already be recognised.
    pub fn create_for_driver(&self) -> Result<(), TunnelError> {
        if !Path::new(DEVICE_FOR_DRIVERS).exists() {
            return Err(TunnelError::Failed(format!(
                "{DEVICE_FOR_DRIVERS} is missing. The container needs `--device {DEVICE_FOR_DRIVERS}`."
            )));
        }
        let [first_name, lasting_name] = self.secret_names();
        ip(&[
            "tuntap",
            "add",
            "dev",
            &first_name,
            "mode",
            "tun",
            "vnet_hdr",
        ])?;
        let property = ["dev", &first_name, "altname", &lasting_name];
        ip(&[&["link", "property", "add"], &property[..]].concat())?;
        let name = self.name.as_str();
        ip(&["link", "set", "dev", &first_name, "name", name])?;
        Ok(())
    }

    /// Nobody else can guess these. Linux finds interfaces by either of them.
    fn secret_names(&self) -> [String; 2] {
        let number = self.index;
        [format!("wgp{number:x}"), format!("wgp-{number:x}")]
    }

    pub fn index(&self) -> u32 {
        self.index
    }

    pub fn name(&self) -> &InterfaceName {
        &self.name
    }

    /// False if something removed, renamed or replaced it.
    pub fn is_in_place(&self) -> Result<bool, TunnelError> {
        Ok(self.current_name()?.as_deref() == Some(self.name.as_str()))
    }

    /// Under whatever name.
    pub fn exists(&self) -> Result<bool, TunnelError> {
        Ok(self.current_name()?.is_some())
    }

    /// Whether nothing has the name of this interface, not even itself.
    pub fn is_name_free(&self) -> Result<bool, TunnelError> {
        Ok(index_of(self.name.as_str())?.is_none())
    }

    fn current_name(&self) -> Result<Option<String>, TunnelError> {
        if let Some(name) = name_of(self.index)? {
            return Ok(Some(name));
        }
        for name in self.secret_names() {
            if let Some(index) = index_of(&name)? {
                return name_of(index);
            }
        }
        Ok(None)
    }

    pub fn add_address(&self, address: &str) -> Result<(), TunnelError> {
        Ok(ip(&["address", "add", address, "dev", self.name.as_str()])?)
    }

    pub fn set_mtu(&self, mtu: u32) -> Result<(), TunnelError> {
        let mtu = mtu.to_string();
        Ok(ip(&[
            "link",
            "set",
            "dev",
            self.name.as_str(),
            "mtu",
            &mtu,
        ])?)
    }

    pub fn turn_on(&self) -> Result<(), TunnelError> {
        Ok(ip(&["link", "set", "dev", self.name.as_str(), "up"])?)
    }

    /// Under whatever name it has by now.
    pub fn delete(&self) -> Result<(), TunnelError> {
        if let Some(name) = self.current_name()? {
            ip(&["link", "delete", "dev", &name])?;
        }
        Ok(())
    }
}

/// Far above the numbers that Linux gives out by itself.
fn random_index() -> io::Result<u32> {
    let mut bytes = [0; 4];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(LOWEST_OWN_INDEX | (u32::from_le_bytes(bytes) & (LOWEST_OWN_INDEX - 1)))
}

/// Kernels before version 5 only answer with a number, which `ip` translates.
fn is_unknown_kind(complaint: &str) -> bool {
    complaint.contains("Unknown device type") || is_unsupported(complaint)
}

fn index_of(name: &str) -> Result<Option<u32>, TunnelError> {
    found(any_socket().and_then(|socket| name_to_index(&socket, name)))
}

fn name_of(index: u32) -> Result<Option<String>, TunnelError> {
    found(any_socket().and_then(|socket| index_to_name(&socket, index)))
}

/// Linux answers questions about interfaces through any socket.
fn any_socket() -> Result<OwnedFd, Errno> {
    socket(AddressFamily::INET, SocketType::DGRAM, None)
}

fn found<T>(answer: Result<T, Errno>) -> Result<Option<T>, TunnelError> {
    match answer {
        Ok(value) => Ok(Some(value)),
        Err(Errno::NODEV | Errno::NXIO) => Ok(None),
        Err(error) => {
            let reason = format!("Could not look for an interface: {error}");
            Err(TunnelError::Failed(reason))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_say_that_wireguard_is_missing_is_understood() {
        for complaint in [
            "Error: Unknown device type.",
            "RTNETLINK answers: Operation not supported",
            "RTNETLINK answers: Not supported",
        ] {
            assert!(is_unknown_kind(complaint), "{complaint}");
        }
        assert!(!is_unknown_kind(
            "RTNETLINK answers: Operation not permitted"
        ));
    }
}
