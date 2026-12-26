use perigee_core::{
    address::{Family, Subnet},
    model::Client,
};

pub fn families(ipv6: bool) -> impl Iterator<Item = Family> {
    [Some(Family::V4), ipv6.then_some(Family::V6)]
        .into_iter()
        .flatten()
}

pub fn own_address(client: &Client, family: Family) -> Option<Subnet> {
    let address = match family {
        Family::V4 => &client.ipv4_address,
        Family::V6 => &client.ipv6_address,
    };
    let own = address.parse::<Subnet>().ok();
    own.filter(|own| own.family() == family && own.prefix() == family.bits())
}

/// The networks behind a device.
pub fn sites(client: &Client, family: Family) -> impl Iterator<Item = Subnet> {
    let own = own_address(client, family);
    let sites = client.server_allowed_ips.iter();
    let sites = sites.filter_map(|site| Some(site.parse::<Subnet>().ok()?.network()));
    sites.filter(move |site| site.family() == family && Some(*site) != own)
}
