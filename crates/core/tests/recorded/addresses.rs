use std::collections::HashSet;

use perigee_core::{
    address::{Address, Subnet},
    routing_table::RoutingTable,
};
use serde::Deserialize;

use crate::recording;

#[derive(Deserialize)]
struct NormalizedAddress {
    text: String,
    normalized: String,
}

#[test]
fn addresses_are_written_the_same_way() {
    for case in recording::<Vec<NormalizedAddress>>("addresses") {
        let address: Address = case.text.parse().unwrap();
        assert_eq!(address.to_string(), case.normalized, "{}", case.text);
    }
}

#[derive(Deserialize)]
struct SubnetCase {
    text: String,
    network: String,
    gateway: String,
    prefix: String,
    assigned: Vec<String>,
    assignable: Vec<AssignableCase>,
    fits: Vec<FitCase>,
}

#[derive(Deserialize)]
struct AssignableCase {
    address: String,
    allowed: bool,
}

#[derive(Deserialize)]
struct FitCase {
    count: usize,
    fits: bool,
}

#[test]
fn subnets_hand_out_the_same_addresses() {
    for case in recording::<Vec<SubnetCase>>("subnets") {
        let subnet: Subnet = case.text.parse().unwrap();
        let text = &case.text;
        assert_eq!(subnet.network().to_string(), case.network, "{text}");
        assert_eq!(subnet.gateway().to_string(), case.gateway, "{text}");
        assert_eq!(subnet.prefix().to_string(), case.prefix, "{text}");
        assert_eq!(first_three_free(subnet), case.assigned, "{text}");
        for AssignableCase { address, allowed } in case.assignable {
            let answer = subnet.can_assign(address.parse().unwrap());
            assert_eq!(answer, allowed, "{address} in {text}");
        }
        for FitCase { count, fits } in case.fits {
            assert_eq!(
                subnet.ensure_room_for(count).is_ok(),
                fits,
                "{count} in {text}"
            );
        }
    }
}

fn first_three_free(subnet: Subnet) -> Vec<String> {
    let mut used = HashSet::new();
    let next = || {
        let address = subnet.next_free(&used).ok()?;
        used.insert(address);
        Some(address.to_string())
    };
    std::iter::from_fn(next).take(3).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecognitionCase {
    text: String,
    is_ip: bool,
    is_cidr: bool,
}

#[test]
fn the_same_text_counts_as_an_address_or_subnet() {
    let has_zone = |case: &RecognitionCase| case.text.contains('%');
    let cases = recording::<Vec<RecognitionCase>>("recognition");
    for case in cases.iter().filter(|case| !has_zone(case)) {
        let is_subnet = case.text.contains('/') && case.text.parse::<Subnet>().is_ok();
        assert_eq!(
            case.text.parse::<Address>().is_ok(),
            case.is_ip,
            "{:?}",
            case.text
        );
        assert_eq!(is_subnet, case.is_cidr, "{:?}", case.text);
    }
}

#[test]
fn addresses_with_a_zone_are_refused_unlike_the_original() {
    assert!("fe80::1%eth0".parse::<Address>().is_err());
    assert!("fe80::1%eth0/64".parse::<Subnet>().is_err());
}

#[derive(Deserialize)]
struct RoutingTableCase {
    text: String,
    id: Option<u32>,
}

#[test]
fn routing_table_ids_have_the_same_value() {
    for case in recording::<Vec<RoutingTableCase>>("routing-tables") {
        let id = match RoutingTable::parse(&case.text) {
            Some(RoutingTable::Id(id)) => Some(id),
            Some(RoutingTable::Auto | RoutingTable::Off) | None => None,
        };
        assert_eq!(id, case.id, "{:?}", case.text);
    }
}
