//! Asks and tells `wg`, or its counterpart for `AmneziaWG`.

use std::{collections::HashMap, process::Command, sync::atomic::AtomicBool};

use jiff::Timestamp;
use perigee_core::{
    address::Subnet,
    config::{ConfigOptions, Protocol, tunnel_config},
    interface_name::InterfaceName,
    model::{Client, Interface},
};

use crate::{
    PeerStatus, TunnelError,
    program::{ProgramError, output_of, output_unless},
};

const NOTHING: &str = "(none)";
const HIDDEN: &str = "(hidden)";

#[derive(Debug, Clone, Copy)]
pub struct WireGuard {
    program: &'static str,
    pub link_kind: &'static str,
}

/// What a running tunnel says about itself.
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub port: String,
    /// Marks the packets of the tunnel itself, or `off`.
    pub firewall_mark: String,
    pub peers: Vec<PeerStatus>,
    /// The public keys of those who may send from these addresses.
    pub owners: HashMap<Subnet, String>,
}

impl From<Protocol> for WireGuard {
    fn from(protocol: Protocol) -> Self {
        match protocol {
            Protocol::WireGuard => Self {
                program: "wg",
                link_kind: "wireguard",
            },
            Protocol::AmneziaWg => Self {
                program: "awg",
                link_kind: "amneziawg",
            },
        }
    }
}

impl WireGuard {
    pub fn report(self, name: &InterfaceName) -> Result<Report, TunnelError> {
        let command = self.command(&["show", name.as_str(), "dump"]);
        let dump = output_of(command, None)?;
        read_report(dump.expose())
            .ok_or_else(|| TunnelError::Failed(format!("{} gave an unknown answer", self.program)))
    }

    /// Changes only what differs, so other devices stay connected.
    pub fn sync(
        self,
        interface: &Interface,
        clients: &[Client],
        options: ConfigOptions,
    ) -> Result<(), TunnelError> {
        let name = &interface.name;
        let mark = self.report(name)?.firewall_mark;
        let config = tunnel_config(interface, clients, &mark, options);
        let command = self.command(&["syncconf", name.as_str(), "/dev/stdin"]);
        output_of(command, Some(&config)).map_err(hide_settings)?;
        Ok(())
    }

    pub fn set_endpoint(
        self,
        name: &InterfaceName,
        public_key: &str,
        endpoint: &str,
        is_unwanted: &AtomicBool,
    ) -> Result<(), TunnelError> {
        let name = name.as_str();
        let command = self.command(&["set", name, "peer", public_key, "endpoint", endpoint]);
        output_unless(is_unwanted, command, None)?;
        Ok(())
    }

    /// Marks the packets of the tunnel itself.
    pub fn set_firewall_mark(self, name: &InterfaceName, mark: u32) -> Result<(), TunnelError> {
        let command = self.command(&["set", name.as_str(), "fwmark", &mark.to_string()]);
        output_of(command, None)?;
        Ok(())
    }

    pub fn remove_peers(
        self,
        name: &InterfaceName,
        public_keys: &[String],
    ) -> Result<(), TunnelError> {
        if public_keys.is_empty() {
            return Ok(());
        }
        let mut command = self.command(&["set", name.as_str()]);
        for key in public_keys {
            command.args(["peer", key, "remove"]);
        }
        output_of(command, None)?;
        Ok(())
    }

    fn command(self, arguments: &[&str]) -> Command {
        let mut command = Command::new(self.program);
        // Otherwise one device with an unknown host name delays all others for
        // more than a minute.
        command.env("WG_ENDPOINT_RESOLUTION_RETRIES", "0");
        command.args(arguments);
        command
    }
}

impl Report {
    pub fn mark(&self) -> Option<u32> {
        let digits = self.firewall_mark.strip_prefix("0x")?;
        u32::from_str_radix(digits, 16).ok()
    }
}

/// `wg` quotes settings that it cannot read, and errors reach the log.
fn hide_settings(error: ProgramError) -> ProgramError {
    let ProgramError::Failed { program, complaint } = error else {
        return error;
    };
    let lines = complaint.lines().map(|line| {
        let Some((before, quoted)) = line.split_once('`') else {
            return line.to_owned();
        };
        let after = quoted.rsplit_once('\'').map_or("", |(_, after)| after);
        format!("{before}{HIDDEN}{after}")
    });
    ProgramError::Failed {
        program,
        complaint: lines.collect::<Vec<_>>().join("\n"),
    }
}

/// One line about the tunnel, then one for each device, separated by tabs.
fn read_report(dump: &str) -> Option<Report> {
    let mut lines = dump.lines();
    let mut own = lines.next()?.split('\t');
    let port = own.nth(2)?.to_owned();
    let firewall_mark = own.next_back()?.to_owned();
    let mut peers = Vec::new();
    let mut owners = HashMap::new();
    for line in lines {
        let (peer, subnets) = read_peer(line)?;
        owners.extend(
            subnets
                .into_iter()
                .map(|own| (own, peer.public_key.clone())),
        );
        peers.push(peer);
    }
    Some(Report {
        port,
        firewall_mark,
        peers,
        owners,
    })
}

fn read_peer(line: &str) -> Option<(PeerStatus, Vec<Subnet>)> {
    let mut fields = line.split('\t');
    let public_key = fields.next()?.to_owned();
    let _pre_shared_key = fields.next()?;
    let endpoint = Some(fields.next()?).filter(|endpoint| *endpoint != NOTHING);
    let subnets = Some(fields.next()?).filter(|subnets| *subnets != NOTHING);
    let subnets = subnets.into_iter().flat_map(|subnets| subnets.split(','));
    let subnets = subnets
        .map(|subnet| subnet.parse().ok())
        .collect::<Option<_>>()?;
    let handshake = fields.next()?.parse().ok()?;
    let peer = PeerStatus {
        public_key,
        endpoint: endpoint.map(str::to_owned),
        latest_handshake: match handshake {
            0 => None,
            second => Some(Timestamp::from_second(second).ok()?),
        },
        received_bytes: fields.next()?.parse().ok()?,
        sent_bytes: fields.next()?.parse().ok()?,
    };
    Some((peer, subnets))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_tunnel_and_its_peers() {
        let dump = "private\tpublic\t51820\toff\n\
            a=\t(none)\t(none)\t10.8.0.2/32\t0\t0\t0\toff\n\
            b=\tshared\t[2001:db8::1]:4000\t10.8.0.3/32,fd00::3/128\t1766600000\t18446744073709551615\t7\t25\n";
        let report = read_report(dump).unwrap();
        assert_eq!(
            (report.port.as_str(), report.firewall_mark.as_str()),
            ("51820", "off")
        );
        let [quiet, busy] = report.peers.as_slice() else {
            panic!("two peers expected");
        };
        assert_eq!((&quiet.endpoint, quiet.latest_handshake), (&None, None));
        assert_eq!(busy.endpoint.as_deref(), Some("[2001:db8::1]:4000"));
        let handshake = Timestamp::from_second(1_766_600_000).unwrap();
        assert_eq!(busy.latest_handshake, Some(handshake));
        assert_eq!((busy.received_bytes, busy.sent_bytes), (u64::MAX, 7));
        let owner = |subnet: &str| {
            report
                .owners
                .get(&subnet.parse().unwrap())
                .map(String::as_str)
        };
        assert_eq!(owner("10.8.0.2/32"), Some("a="));
        assert_eq!(owner("fd00::3/128"), Some("b="));
        assert_eq!(report.owners.len(), 3);
    }

    #[test]
    fn reads_the_longer_first_line_of_amneziawg() {
        let dump = "private\tpublic\t51820\t5\t50\t1000\t0\t0\t1\t2\t3\t4\t0xca6c\n";
        let report = read_report(dump).unwrap();
        assert_eq!(
            (report.port.as_str(), report.firewall_mark.as_str()),
            ("51820", "0xca6c")
        );
    }

    #[test]
    fn an_incomplete_answer_is_no_answer() {
        assert_eq!(read_report(""), None);
        assert_eq!(read_report("private\tpublic\t1\toff\na=\t(none)\n"), None);
    }

    #[test]
    fn keys_do_not_reach_the_log() {
        let hide = |complaint: &str| {
            let program = "wg".to_owned();
            let complaint = complaint.to_owned();
            hide_settings(ProgramError::Failed { program, complaint }).to_string()
        };
        let shown = hide("Key is not correct: `it's secret'\nLine unrecognized: `cut");
        assert_eq!(
            shown,
            "wg failed: Key is not correct: (hidden)\nLine unrecognized: (hidden)"
        );
        assert_eq!(
            hide("Address already in use"),
            "wg failed: Address already in use"
        );
    }
}
