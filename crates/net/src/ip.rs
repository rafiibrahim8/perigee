//! Asks and tells `ip` about interfaces, addresses and routes.

use std::{net::IpAddr, process::Command};

use perigee_core::interface_name::InterfaceName;
use serde::{Deserialize, de::DeserializeOwned};

use crate::{
    LocalAddress, TunnelError,
    program::{ProgramError, output_of},
};

pub fn ip(arguments: &[&str]) -> Result<(), ProgramError> {
    let mut command = Command::new("ip");
    command.args(arguments);
    output_of(command, None).map(drop)
}

/// Whether the kernel lacks something. The words come from the C library, and
/// each one has its own.
pub fn is_unsupported(complaint: &str) -> bool {
    complaint.to_lowercase().contains("not supported")
}

pub fn ask_ip<T: DeserializeOwned>(arguments: &[&str]) -> Result<Vec<T>, TunnelError> {
    let mut command = Command::new("ip");
    command.arg("-json").args(arguments);
    read_list(output_of(command, None)?.expose())
}

/// Without results, some versions print nothing instead of an empty list.
fn read_list<T: DeserializeOwned>(text: &str) -> Result<Vec<T>, TunnelError> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(text)
        .map_err(|error| TunnelError::Failed(format!("ip gave an unknown answer: {error}")))
}

#[derive(Deserialize)]
struct Device {
    #[serde(rename = "ifname")]
    name: String,
    flags: Vec<String>,
    #[serde(rename = "addr_info")]
    addresses: Vec<DeviceAddress>,
}

#[derive(Deserialize)]
struct DeviceAddress {
    local: Option<IpAddr>,
}

impl Device {
    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|own| own == flag)
    }
}

/// The addresses of every working device that leads to other computers.
pub fn local_addresses() -> Result<Vec<LocalAddress>, TunnelError> {
    Ok(usable_addresses(ask_ip(&["address", "show"])?))
}

pub fn addresses_of(interface: &InterfaceName) -> Result<Vec<IpAddr>, TunnelError> {
    let devices: Vec<Device> = ask_ip(&["address", "show", "dev", interface.as_str()])?;
    let addresses = devices.into_iter().flat_map(|device| device.addresses);
    Ok(addresses.filter_map(|address| address.local).collect())
}

fn usable_addresses(devices: Vec<Device>) -> Vec<LocalAddress> {
    let is_usable = |device: &Device| device.has("LOWER_UP") && !device.has("LOOPBACK");
    let devices = devices.into_iter().filter(is_usable);
    devices
        .flat_map(|device| {
            let addresses = device.addresses.into_iter();
            addresses.filter_map(move |address| {
                Some(LocalAddress {
                    device: device.name.clone(),
                    address: address.local?,
                })
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_working_devices_to_other_computers_count() {
        let devices = r#"[
            {"ifname":"lo","flags":["LOOPBACK","UP","LOWER_UP"],"addr_info":[{"local":"127.0.0.1"}]},
            {"ifname":"eth0","flags":["UP","LOWER_UP"],"addr_info":[{"local":"192.0.2.1"},{"local":"2001:db8::1"},{}]},
            {"ifname":"eth1","flags":["NO-CARRIER","UP"],"addr_info":[{"local":"192.0.2.9"}]}
        ]"#;
        let found = usable_addresses(read_list(devices).unwrap());
        let found: Vec<_> = found
            .iter()
            .map(|found| format!("{} {}", found.device, found.address))
            .collect();
        assert_eq!(found, ["eth0 192.0.2.1", "eth0 2001:db8::1"]);
    }

    #[test]
    fn no_answer_is_an_empty_list() {
        assert!(read_list::<Device>("\n").unwrap().is_empty());
        assert!(read_list::<Device>("Error").is_err());
    }
}
