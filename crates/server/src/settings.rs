//! What the environment decides. Everything else is set in the web interface.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use perigee_core::{
    address::{Address, Subnet},
    config::{ConfigOptions, Protocol},
    interface_name::InterfaceName,
    model::OAuthProvider,
    permission::Role,
    secret::Secret,
};
use perigee_net::Carrier;
use thiserror::Error;

#[derive(Debug, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct InvalidSettings(String);

type Read<T> = Result<T, InvalidSettings>;

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is an independent choice"
)]
pub struct Settings {
    pub listen_on: SocketAddr,
    pub interface: InterfaceName,
    pub protocol: Protocol,
    pub carrier: Carrier,
    pub ipv6: bool,
    /// Visitors use plain HTTP, so cookies cannot insist on HTTPS.
    pub insecure: bool,
    pub trusted_proxies: Vec<Subnet>,
    pub checks_for_updates: bool,
    /// Hooks run as root. Locked, they can only be changed on the server.
    pub hooks_are_locked: bool,
    pub password_login: bool,
    pub oauth: OAuthSettings,
    pub initial_setup: Option<InitialSetup>,
}

#[derive(Debug, Clone, Default)]
pub struct OAuthSettings {
    pub providers: Vec<ProviderSettings>,
    /// Absent when any email address may sign in.
    pub allowed_domains: Option<Vec<String>>,
    /// The role of people who sign in for the first time. Absent when an
    /// administrator must create their account.
    pub registers_as: Option<Role>,
    pub auto_launch: Option<OAuthProvider>,
}

#[derive(Debug, Clone)]
pub struct ProviderSettings {
    pub provider: OAuthProvider,
    pub name: String,
    pub server: String,
    pub client_id: String,
    pub client_secret: Secret,
}

/// As written in the environment. It only matters, and is only checked, until
/// the setup is done.
#[derive(Debug, Clone, Default)]
pub struct InitialSetup {
    pub username: Option<String>,
    pub password: Option<Secret>,
    pub host: Option<String>,
    pub port: Option<String>,
    pub ipv4_subnet: Option<String>,
    pub ipv6_subnet: Option<String>,
    pub dns: Option<Vec<String>>,
    pub allowed_ips: Option<Vec<String>>,
}

impl Settings {
    pub fn read(
        variable: impl Fn(&str) -> Option<String>,
        has_amneziawg: impl FnOnce() -> bool,
    ) -> Read<Self> {
        let environment = Environment { variable };
        environment.refuse_version_14()?;
        Ok(Self {
            listen_on: environment.listen_on()?,
            interface: environment.interface()?,
            protocol: environment.protocol(has_amneziawg),
            carrier: environment.carrier()?,
            ipv6: !environment.is_on("DISABLE_IPV6"),
            insecure: environment.is_on("INSECURE"),
            trusted_proxies: environment.trusted_proxies()?,
            checks_for_updates: !environment.is_on("DISABLE_VERSION_CHECK"),
            hooks_are_locked: environment.is_on("LOCK_HOOKS"),
            password_login: !environment.is_on("DISABLE_PASSWORD_AUTH"),
            oauth: environment.oauth()?,
            initial_setup: environment.initial_setup()?,
        })
    }

    pub fn config_options(&self) -> ConfigOptions {
        ConfigOptions {
            protocol: self.protocol,
            ipv6: self.ipv6,
            ui_port: self.listen_on.port(),
        }
    }
}

struct Environment<V> {
    variable: V,
}

impl<V: Fn(&str) -> Option<String>> Environment<V> {
    fn text(&self, name: &str) -> Option<String> {
        (self.variable)(name)
    }

    fn filled(&self, name: &str) -> Option<String> {
        self.text(name).filter(|text| !text.is_empty())
    }

    fn is_on(&self, name: &str) -> bool {
        self.text(name).as_deref() == Some("true")
    }

    fn list(&self, name: &str) -> Option<Vec<String>> {
        let text = self.text(name)?;
        Some(
            text.split(',')
                .map(|entry| entry.trim().to_owned())
                .collect(),
        )
    }

    /// Container platforms hand over secrets as files.
    fn secret(&self, name: &str) -> Read<Option<Secret>> {
        let file_variable = format!("{name}_FILE");
        let value = self.text(name).map(Secret::new);
        let Some(path) = self.text(&file_variable) else {
            return Ok(value);
        };
        if value.is_some() {
            return Err(invalid(format!(
                "Set only one of {name} and {file_variable}"
            )));
        }
        let secret = std::fs::read(path).map_err(|_| {
            invalid(format!(
                "Cannot read the secret file specified by {file_variable}"
            ))
        })?;
        let secret = zeroize::Zeroizing::new(secret);
        let secret = std::str::from_utf8(&secret).map_err(|_| {
            invalid(format!(
                "The secret file specified by {file_variable} contains invalid UTF-8"
            ))
        })?;
        let line = secret.strip_suffix('\n').unwrap_or(secret);
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            return Err(invalid(format!(
                "The secret file specified by {file_variable} is empty"
            )));
        }
        Ok(Some(Secret::new(line)))
    }

    /// These variables show that nobody read the guide to this version.
    fn refuse_version_14(&self) -> Read<()> {
        let old = ["PASSWORD", "PASSWORD_HASH"];
        match old.into_iter().find(|name| self.filled(name).is_some()) {
            None => Ok(()),
            Some(name) => Err(invalid(format!(
                "{name} belongs to wg-easy 14. Please follow https://wg-easy.github.io/wg-easy/latest/advanced/migrate/from-14-to-15/ to migrate."
            ))),
        }
    }

    fn listen_on(&self) -> Read<SocketAddr> {
        let port = self
            .filled("PORT")
            .ok_or_else(|| invalid("Missing environment variable: PORT"))?;
        let port = port
            .parse()
            .map_err(|_| invalid(format!("PORT is not a port number: {port}")))?;
        let host = self.filled("HOST");
        let host = host.map_or(Ok(IpAddr::V4(Ipv4Addr::UNSPECIFIED)), |host| {
            host.parse()
                .map_err(|_| invalid(format!("HOST is not an IP address: {host}")))
        })?;
        Ok(SocketAddr::new(host, port))
    }

    fn interface(&self) -> Read<InterfaceName> {
        match self.text("WG_INTERFACE") {
            None => Ok(InterfaceName::default()),
            Some(name) => name.parse().map_err(invalid),
        }
    }

    fn protocol(&self, has_amneziawg: impl FnOnce() -> bool) -> Protocol {
        if !self.is_on("EXPERIMENTAL_AWG") {
            return Protocol::WireGuard;
        }
        let choice = self.text("OVERRIDE_AUTO_AWG");
        let uses_amneziawg = match choice.map(|choice| choice.to_lowercase()).as_deref() {
            Some("awg") => true,
            Some("wg") => false,
            _ => has_amneziawg(),
        };
        if uses_amneziawg {
            Protocol::AmneziaWg
        } else {
            Protocol::WireGuard
        }
    }

    /// Each image sets this to what it contains.
    fn carrier(&self) -> Read<Carrier> {
        match self.filled("TUNNEL_DRIVER").as_deref() {
            None | Some("kernel") => Ok(Carrier::Kernel),
            Some("userspace") => Ok(Carrier::Program),
            Some(_) => Err(invalid("TUNNEL_DRIVER must be kernel or userspace")),
        }
    }

    fn trusted_proxies(&self) -> Read<Vec<Subnet>> {
        let entries = self.list("TRUSTED_PROXIES").unwrap_or_default();
        entries
            .iter()
            .filter(|entry| !entry.is_empty())
            .map(|entry| {
                let address: Option<Address> = entry.parse().ok();
                let subnet = address.map_or_else(
                    || entry.clone(),
                    |address| format!("{address}/{}", address.family().bits()),
                );
                subnet
                    .parse()
                    .map_err(|_| invalid(format!("Invalid trusted proxy: {entry}")))
            })
            .collect()
    }

    fn oauth(&self) -> Read<OAuthSettings> {
        let wanted = self.list("OAUTH_PROVIDERS").unwrap_or_default();
        let mut providers: Vec<ProviderSettings> = Vec::new();
        for name in &wanted {
            let provider = provider_named(name).map(|provider| self.provider(provider));
            if let Some(settings) = provider.transpose()?.flatten() {
                let is_repeated = providers
                    .iter()
                    .any(|known| known.provider == settings.provider);
                if !is_repeated {
                    providers.push(settings);
                }
            }
        }
        let auto_launch = self.text("OAUTH_AUTO_LAUNCH");
        let auto_launch = auto_launch
            .and_then(|name| provider_named(&name))
            .filter(|wanted| providers.iter().any(|known| known.provider == *wanted));
        Ok(OAuthSettings {
            providers,
            allowed_domains: self.list("OAUTH_ALLOWED_DOMAINS"),
            registers_as: self.registers_as()?,
            auto_launch,
        })
    }

    /// Nothing if the provider is wanted but not configured.
    fn provider(&self, provider: OAuthProvider) -> Read<Option<ProviderSettings>> {
        let (prefix, name, server) = match provider {
            OAuthProvider::Google => (
                "OAUTH_GOOGLE",
                "Google".to_owned(),
                Some("https://accounts.google.com".to_owned()),
            ),
            OAuthProvider::GitHub => (
                "OAUTH_GITHUB",
                "GitHub".to_owned(),
                Some("https://github.com/login/oauth".to_owned()),
            ),
            OAuthProvider::Oidc => (
                "OAUTH_OIDC",
                self.text("OAUTH_OIDC_NAME")
                    .unwrap_or_else(|| "OIDC".to_owned()),
                self.filled("OAUTH_OIDC_SERVER"),
            ),
        };
        let client_id = self.filled(&format!("{prefix}_CLIENT_ID"));
        let client_secret = self
            .secret(&format!("{prefix}_CLIENT_SECRET"))?
            .filter(|secret| !secret.expose().is_empty());
        let (Some(client_id), Some(client_secret)) = (client_id, client_secret) else {
            return Ok(None);
        };
        let server = server
            .ok_or_else(|| invalid(format!("Missing environment variable: {prefix}_SERVER")))?;
        if !server.starts_with("https://") {
            return Err(invalid(format!("{prefix}_SERVER must start with https://")));
        }
        Ok(Some(ProviderSettings {
            provider,
            name,
            server,
            client_id,
            client_secret,
        }))
    }

    fn registers_as(&self) -> Read<Option<Role>> {
        if !self.is_on("OAUTH_AUTO_REGISTER") {
            return Ok(None);
        }
        match self.filled("OAUTH_AUTO_REGISTER_ROLE").as_deref() {
            None | Some("admin") => Ok(Some(Role::Admin)),
            Some("client") => Ok(Some(Role::Client)),
            Some(_) => Err(invalid("OAUTH_AUTO_REGISTER_ROLE must be admin or client")),
        }
    }

    fn initial_setup(&self) -> Read<Option<InitialSetup>> {
        let password = self.secret("INIT_PASSWORD")?;
        if !self.is_on("INIT_ENABLED") {
            return Ok(None);
        }
        Ok(Some(InitialSetup {
            username: self.filled("INIT_USERNAME"),
            password: password.filter(|password| !password.expose().is_empty()),
            host: self.filled("INIT_HOST"),
            port: self.filled("INIT_PORT"),
            ipv4_subnet: self.filled("INIT_IPV4_CIDR"),
            ipv6_subnet: self.filled("INIT_IPV6_CIDR"),
            dns: self.list("INIT_DNS"),
            allowed_ips: self.list("INIT_ALLOWED_IPS"),
        }))
    }
}

pub fn provider_named(name: &str) -> Option<OAuthProvider> {
    match name {
        "google" => Some(OAuthProvider::Google),
        "github" => Some(OAuthProvider::GitHub),
        "oidc" => Some(OAuthProvider::Oidc),
        _ => None,
    }
}

pub fn provider_id(provider: OAuthProvider) -> &'static str {
    match provider {
        OAuthProvider::Google => "google",
        OAuthProvider::GitHub => "github",
        OAuthProvider::Oidc => "oidc",
    }
}

#[expect(clippy::needless_pass_by_value, reason = "fits every `map_err`")]
fn invalid(problem: impl ToString) -> InvalidSettings {
    InvalidSettings(problem.to_string())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn read(variables: &[(&str, &str)]) -> Read<Settings> {
        let find = |name: &str| {
            let mut all = [("PORT", "51821")].iter().chain(variables).rev();
            let found = all.find(|(known, _)| *known == name);
            found.map(|(_, value)| (*value).to_owned())
        };
        Settings::read(find, || true)
    }

    fn problem(variables: &[(&str, &str)]) -> String {
        read(variables).unwrap_err().to_string()
    }

    #[test]
    fn the_kernel_carries_the_tunnel_unless_told_otherwise() {
        let carrier = |variables: &[_]| read(variables).unwrap().carrier;
        assert_eq!(carrier(&[]), Carrier::Kernel);
        assert_eq!(carrier(&[("TUNNEL_DRIVER", "kernel")]), Carrier::Kernel);
        assert_eq!(carrier(&[("TUNNEL_DRIVER", "userspace")]), Carrier::Program);
        assert!(problem(&[("TUNNEL_DRIVER", "auto")]).starts_with("TUNNEL_DRIVER must"));
    }

    #[test]
    fn nothing_but_the_port_is_needed_and_the_defaults_are_safe() {
        let settings = read(&[]).unwrap();
        assert_eq!(settings.listen_on.to_string(), "0.0.0.0:51821");
        assert_eq!(settings.interface.as_str(), "wg0");
        assert_eq!(settings.protocol, Protocol::WireGuard);
        assert!(!settings.insecure && settings.password_login && settings.ipv6);
        assert!(settings.trusted_proxies.is_empty());
        assert!(settings.oauth.providers.is_empty());
        assert_eq!(settings.oauth.registers_as, None);
        assert_eq!(
            problem(&[("PORT", "")]),
            "Missing environment variable: PORT"
        );
        assert!(problem(&[("PORT", "80a")]).starts_with("PORT is not"));
    }

    #[test]
    fn only_the_exact_word_true_switches_something_on() {
        for (value, is_on) in [("true", true), ("TRUE", false), ("1", false), ("", false)] {
            assert_eq!(read(&[("INSECURE", value)]).unwrap().insecure, is_on);
        }
    }

    #[test]
    fn amneziawg_is_found_or_chosen() {
        let protocol = |variables: &[_]| read(variables).unwrap().protocol;
        let experimental = ("EXPERIMENTAL_AWG", "true");
        assert_eq!(protocol(&[experimental]), Protocol::AmneziaWg);
        let choose = |choice| protocol(&[experimental, ("OVERRIDE_AUTO_AWG", choice)]);
        assert_eq!(choose("WG"), Protocol::WireGuard);
        assert_eq!(choose("awg"), Protocol::AmneziaWg);
        let without_experiment = protocol(&[("OVERRIDE_AUTO_AWG", "awg")]);
        assert_eq!(without_experiment, Protocol::WireGuard);
    }

    #[test]
    fn trusted_proxies_are_addresses_or_subnets() {
        let settings = read(&[("TRUSTED_PROXIES", "172.18.0.2, fd00::/8,")]).unwrap();
        let proxies: Vec<_> = settings
            .trusted_proxies
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(proxies, ["172.18.0.2/32", "fd00::/8"]);
        assert_eq!(
            problem(&[("TRUSTED_PROXIES", "proxy.example")]),
            "Invalid trusted proxy: proxy.example"
        );
    }

    #[test]
    fn oauth_providers_need_a_complete_configuration() {
        let google = [
            ("OAUTH_PROVIDERS", "google, github,google,other"),
            ("OAUTH_GOOGLE_CLIENT_ID", "id"),
            ("OAUTH_GOOGLE_CLIENT_SECRET", "secret"),
            ("OAUTH_AUTO_LAUNCH", "github"),
        ];
        let oauth = read(&google).unwrap().oauth;
        let ids: Vec<_> = oauth
            .providers
            .iter()
            .map(|settings| provider_id(settings.provider))
            .collect();
        assert_eq!(ids, ["google"]);
        assert_eq!(oauth.auto_launch, None);

        let oidc = |server| {
            read(&[
                ("OAUTH_PROVIDERS", "oidc"),
                ("OAUTH_OIDC_CLIENT_ID", "id"),
                ("OAUTH_OIDC_CLIENT_SECRET", "secret"),
                ("OAUTH_OIDC_SERVER", server),
            ])
        };
        assert!(oidc("https://id.example.test").is_ok());
        assert!(oidc("http://id.example.test").is_err());
        assert!(oidc("").is_err());
    }

    #[test]
    fn new_people_become_administrators_only_as_in_wg_easy() {
        let role = |variables: &[_]| read(variables).unwrap().oauth.registers_as;
        let register = ("OAUTH_AUTO_REGISTER", "true");
        assert_eq!(role(&[register]), Some(Role::Admin));
        let as_client = ("OAUTH_AUTO_REGISTER_ROLE", "client");
        assert_eq!(role(&[register, as_client]), Some(Role::Client));
        assert_eq!(role(&[as_client]), None);
        problem(&[register, ("OAUTH_AUTO_REGISTER_ROLE", "Client")]);
    }

    #[test]
    fn secrets_may_come_from_files() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap().to_owned();
        let password = |variables: &[_]| {
            let setup = read(variables)?.initial_setup.unwrap();
            Ok::<_, InvalidSettings>(setup.password.unwrap().expose().to_owned())
        };
        let from_file = [("INIT_ENABLED", "true"), ("INIT_PASSWORD_FILE", &*path)];
        assert!(
            password(&from_file)
                .unwrap_err()
                .to_string()
                .ends_with("is empty")
        );
        file.write_all(b" two\nlines \r\n").unwrap();
        assert_eq!(password(&from_file).unwrap(), " two\nlines ");

        let both = [from_file[0], from_file[1], ("INIT_PASSWORD", "x")];
        assert_eq!(
            problem(&both),
            "Set only one of INIT_PASSWORD and INIT_PASSWORD_FILE"
        );
        file.write_all(&[0xff]).unwrap();
        assert!(problem(&from_file).ends_with("invalid UTF-8"));
        let missing = [from_file[0], ("INIT_PASSWORD_FILE", "/does/not/exist")];
        assert!(problem(&missing).starts_with("Cannot read"));
    }

    #[test]
    fn settings_of_version_14_are_refused() {
        assert!(problem(&[("PASSWORD_HASH", "x")]).contains("from-14-to-15"));
    }
}
