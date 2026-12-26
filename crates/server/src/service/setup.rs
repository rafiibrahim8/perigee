//! The first steps after the installation.

use std::{collections::HashSet, net::Ipv4Addr};

use axum::http::StatusCode;
use perigee_core::{
    address::{Address, Subnet},
    form::{AccountSetup, Form, InitialDefaults, Issue, LegacyImport, ServerSetup, SubnetUpdate},
    legacy::{self, InvalidBackup, LegacyBackup},
    model::User,
    permission::Role,
    secret::Secret,
};
use perigee_store::{NewClient, NewUser, SetupStep, Tables};
use serde_json::json;

use super::{
    changes::move_clients_into_subnets, clients::FIRST_USER, login, session::Administrator,
};
use crate::{
    failure::{Failure, explain_as, refuse},
    http::call::Call,
    panel::Panel,
    security::{
        keys::public_key_of,
        log::{self, Success},
        password::Applicant,
    },
    settings::InitialSetup,
};

/// wg-easy 14 had no IPv6. These are the addresses that version 15 begins with.
const DEFAULT_IPV6_SUBNET: &str = "fdcc:ad94:bacf:61a4::cafe:0/112";

pub fn ensure_step(tables: &Tables, expected: SetupStep) -> Result<(), Failure> {
    let step = tables.general().setup_step()?;
    if step == expected {
        Ok(())
    } else if step == SetupStep::Done {
        Err(refuse(StatusCode::BAD_REQUEST, "Invalid state"))
    } else {
        Err(refuse(StatusCode::BAD_REQUEST, "Invalid step"))
    }
}

pub fn create_administrator(call: &Call, form: &AccountSetup) -> Result<(), Failure> {
    login::ensure_password_login(call)?;
    let applicant = Applicant::stranger(call.visitor);
    let hash = call.panel.passwords.hash(&form.password, applicant)?;
    call.panel.save(|tables| {
        ensure_step(tables, SetupStep::CreateAdministrator)?;
        let administrator = add_user(tables, &form.username, &hash)?;
        log::record(call, tables, &administrator, Success::AdministratorCreated)?;
        let general = tables.general();
        Ok(general.update_setup_step(SetupStep::ConfigureServer)?)
    })
}

pub fn configure_server(call: &Call, _: &Administrator, form: &ServerSetup) -> Result<(), Failure> {
    call.panel.commit_and_restart(|tables| {
        ensure_step(tables, SetupStep::ConfigureServer)?;
        tables.interfaces().update_endpoint(&form.host, form.port)?;
        tables.interfaces().update_port(form.port)?;
        Ok(tables.general().update_setup_step(SetupStep::Done)?)
    })
}

/// Takes over everything from a backup of wg-easy 14.
pub fn import(call: &Call, _: &Administrator, form: &LegacyImport) -> Result<(), Failure> {
    let backup = legacy::parse(form.file.expose()).map_err(|problem| match problem {
        InvalidBackup::NotJson | InvalidBackup::Field(_) => invalid_backup(problem.to_string()),
    })?;
    call.panel.commit_and_restart(|tables| {
        ensure_step(tables, SetupStep::ConfigureServer)?;
        import_backup(tables, &backup)?;
        Ok(tables.general().update_setup_step(SetupStep::Done)?)
    })
}

/// Where a visitor has to go first while the setup is not done, and back once
/// it is.
pub fn redirect(path: &str, step: SetupStep) -> Option<&'static str> {
    let path = path.strip_suffix('/').unwrap_or(path);
    let (first, others): (_, &[&str]) = match step {
        SetupStep::Done => {
            let is_setup = path == "/setup" || path.starts_with("/setup/");
            return is_setup.then_some("/");
        }
        SetupStep::CreateAdministrator => ("/setup/1", &["/setup/2"]),
        SetupStep::ConfigureServer => (
            "/setup/3",
            &["/setup/4", "/setup/migrate", "/login", "/login/2fa"],
        ),
    };
    let is_allowed = path == first || others.contains(&path);
    (!is_allowed).then_some(first)
}

fn import_backup(tables: &Tables, backup: &LegacyBackup) -> Result<(), Failure> {
    let ipv4_subnet = subnet(&format!("{}/24", backup.address))?;
    let ipv6_subnet = subnet(DEFAULT_IPV6_SUBNET)?;
    change_subnets(tables, ipv4_subnet, ipv6_subnet)?;

    let existing = tables.clients().all()?;
    let existing = || existing.iter().map(|saved| &saved.client);
    let mut public_keys: HashSet<String> =
        existing().map(|client| client.public_key.clone()).collect();
    let mut ipv4_addresses: HashSet<Address> = existing()
        .filter_map(|client| client.ipv4_address.parse().ok())
        .collect();
    let mut ipv6_addresses: HashSet<Address> = existing()
        .filter_map(|client| client.ipv6_address.parse().ok())
        .collect();

    let mut check_keys = |private_key: Option<&Secret>, public_key: &str, field: &str| {
        let expected = private_key.map(public_key_of);
        if expected.is_some_and(|expected| expected.as_deref() != Some(public_key)) {
            return Err(invalid_backup(format!("Key pair mismatch at {field}")));
        }
        if !public_keys.insert(public_key.to_owned()) {
            return Err(invalid_backup(format!("Duplicate public key at {field}")));
        }
        Ok(())
    };
    let (private_key, public_key) = (&backup.private_key, &backup.public_key);
    check_keys(Some(private_key), public_key, "server.publicKey")?;
    tables.interfaces().update_keys(private_key, public_key)?;

    let mut defaults = tables.interfaces().defaults()?;
    // The fifth packet of version 15's defaults did not exist in version 14.
    let [.., fifth_packet] = &mut defaults.obfuscation.signature_packets;
    *fifth_packet = None;
    for (index, client) in backup.clients.iter().enumerate() {
        let field = format!("clients.{index}.address");
        if !ipv4_subnet.can_assign(client.address) {
            return Err(invalid_backup(format!("Unusable peer address at {field}")));
        }
        if !ipv4_addresses.insert(client.address) {
            return Err(invalid_backup(format!("Duplicate address at {field}")));
        }
        let field = format!("clients.{index}.publicKey");
        check_keys(client.private_key.as_ref(), &client.public_key, &field)?;
        let ipv6_address = ipv6_subnet.next_free(&ipv6_addresses)?;
        ipv6_addresses.insert(ipv6_address);
        let new = NewClient {
            owner: FIRST_USER,
            name: &client.name,
            ipv4_address: client.address,
            ipv6_address,
            private_key: client.private_key.as_ref(),
            public_key: &client.public_key,
            pre_shared_key: client.pre_shared_key.as_ref(),
            expires_at: client.expires_at.as_deref(),
            enabled: client.enabled,
        };
        tables.clients().insert(&new, &defaults)?;
    }
    Ok(())
}

impl Panel {
    /// Does the setup from the environment, if it is not done yet.
    pub fn initialize(&self, setup: &InitialSetup) -> Result<(), Failure> {
        if self.read(|tables| tables.general().setup_step())? == SetupStep::Done {
            return Ok(());
        }
        let subnets = match (&setup.ipv4_subnet, &setup.ipv6_subnet) {
            (Some(ipv4), Some(ipv6)) => {
                let body = json!({ "ipv4Cidr": ipv4, "ipv6Cidr": ipv6 });
                Some(SubnetUpdate::parse(&body).map_err(unusable)?)
            }
            _ => None,
        };
        let defaults = json!({ "INIT_DNS": setup.dns, "INIT_ALLOWED_IPS": setup.allowed_ips });
        let defaults = InitialDefaults::parse(&defaults).map_err(unusable)?;
        let account = match (&setup.username, &setup.password, &setup.host, &setup.port) {
            (Some(username), Some(password), Some(host), Some(port)) => {
                let password = password.expose();
                let account = json!({
                    "username": username, "password": password, "confirmPassword": password,
                });
                let account = AccountSetup::parse(&account).map_err(unusable)?;
                let port: u32 = port
                    .parse()
                    .map_err(|_| Failure::internal("INIT_PORT is not a number"))?;
                let server = json!({ "host": host, "port": port });
                let server = ServerSetup::parse(&server).map_err(unusable)?;
                let applicant = Applicant::known(Ipv4Addr::LOCALHOST.into());
                let hash = self.passwords.hash(&account.password, applicant)?;
                Some((hash, account, server))
            }
            _ => None,
        };
        self.save(|tables| {
            let interfaces = tables.interfaces();
            if let Some(subnets) = &subnets {
                change_subnets(tables, subnets.ipv4, subnets.ipv6)?;
            }
            if let Some(dns) = &defaults.dns {
                interfaces.update_default_dns(dns)?;
            }
            if let Some(allowed_ips) = &defaults.allowed_ips {
                interfaces.update_default_allowed_ips(allowed_ips)?;
            }
            if let Some((hash, account, server)) = &account {
                add_user(tables, &account.username, hash)?;
                interfaces.update_endpoint(&server.host, server.port)?;
                interfaces.update_port(server.port)?;
                tables.general().update_setup_step(SetupStep::Done)?;
            }
            Ok(())
        })
    }
}

/// Only the very first user becomes an administrator this way.
fn add_user(tables: &Tables, username: &str, hash: &Secret) -> Result<User, Failure> {
    let users = tables.users();
    if users.by_username(username)?.is_some() {
        return Err(refuse(StatusCode::CONFLICT, "User already exists"));
    }
    let role = if users.count()? == 0 {
        Role::Admin
    } else {
        Role::Client
    };
    let id = users.insert(&NewUser {
        username: username.to_owned(),
        password_hash: Some(hash.clone()),
        email: None,
        name: "Administrator".to_owned(),
        role,
        oauth: None,
    })?;
    let created = users.get(id)?;
    created.ok_or_else(|| Failure::internal("the new user is missing"))
}

fn change_subnets(tables: &Tables, ipv4: Subnet, ipv6: Subnet) -> Result<(), Failure> {
    let subnets = SubnetUpdate { ipv4, ipv6 };
    tables.interfaces().update_subnets(&subnets)?;
    move_clients_into_subnets(tables)
}

fn subnet(text: &str) -> Result<Subnet, Failure> {
    text.parse().map_err(Failure::internal)
}

fn invalid_backup(message: String) -> Failure {
    explain_as(StatusCode::BAD_REQUEST, "Invalid v14 backup", message)
}

fn unusable(issues: Vec<Issue>) -> Failure {
    let fields: Vec<_> = issues.into_iter().map(|issue| issue.field).collect();
    let fields = fields.join(", ");
    Failure::internal(format!(
        "The INIT_ variables have unusable values: {fields}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visitors_are_led_through_the_setup() {
        use SetupStep::{ConfigureServer, CreateAdministrator, Done};
        for (path, step, expected) in [
            ("/", CreateAdministrator, Some("/setup/1")),
            ("/login", CreateAdministrator, Some("/setup/1")),
            ("/setup/3", CreateAdministrator, Some("/setup/1")),
            ("/setup/2/", CreateAdministrator, None),
            ("/metrics/json", ConfigureServer, Some("/setup/3")),
            ("/setup/2", ConfigureServer, Some("/setup/3")),
            ("/setup/migrate", ConfigureServer, None),
            ("/login/2fa", ConfigureServer, None),
            ("/setup/4", Done, Some("/")),
            ("/setup", Done, Some("/")),
            ("/setups", Done, None),
            ("/", Done, None),
        ] {
            assert_eq!(redirect(path, step), expected, "{path} {step:?}");
        }
    }
}
