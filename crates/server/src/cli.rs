//! Commands for whoever has access to the server itself.

use std::{
    ffi::OsString,
    fmt::Display,
    io::{self, BufRead, Write},
    net::Ipv4Addr,
};

use clap::{Arg, ArgAction, Command, value_parser};
use jiff::Timestamp;
use perigee_core::{
    config::ConfigOptions,
    form::{Form, PasswordChange},
    model::{ClientId, User},
    secret::Secret,
};
use perigee_store::{SavedClient, SecurityEvent, Store};
use serde_json::json;

use crate::{
    failure::Failure,
    security::password::{Applicant, Passwords},
    service::{clients::FIRST_USER, provisioning},
    settings::{Settings, provider_id},
    start,
};

const LIST: &str = "clients:list";
const QR_CODE: &str = "clients:qr";
const RESET: &str = "db:admin:reset";

pub fn run(arguments: impl IntoIterator<Item = OsString>) -> Result<(), String> {
    let matches = match commands().try_get_matches_from(arguments) {
        Ok(matches) => matches,
        // Help and version arrive here too, and belong on the screen.
        Err(message) if !message.use_stderr() => return show(message),
        Err(message) => return Err(message.to_string()),
    };
    let settings = read_settings()?;
    let result = match matches.subcommand() {
        None => start::run(settings),
        Some((LIST, _)) => list_clients(&settings),
        Some((QR_CODE, choice)) => {
            let id = choice.get_one::<i64>("id").copied().unwrap_or_default();
            let ipv6 = settings.ipv6 && !choice.get_flag("no-ipv6");
            show_qr_code(&settings, ClientId(id), ipv6)
        }
        Some((RESET, choice)) => {
            let password = choice.get_one::<String>("password");
            reset_administrator(&settings, password.map(Secret::new))
        }
        Some((other, _)) => return Err(format!("Unknown command: {other}")),
    };
    result.map_err(|failure| failure.to_string())
}

fn commands() -> Command {
    Command::new("perigee")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Runs the panel, unless a command is given")
        .subcommand(Command::new(LIST).about("List all clients"))
        .subcommand(
            Command::new(QR_CODE)
                .about("Show the QR code of a client")
                .arg(
                    Arg::new("id")
                        .required(true)
                        .value_parser(value_parser!(i64))
                        .help("The number of the client, as clients:list shows it"),
                )
                .arg(
                    Arg::new("no-ipv6")
                        .long("no-ipv6")
                        .action(ArgAction::SetTrue)
                        .help("Leave out IPv6"),
                ),
        )
        .subcommand(
            Command::new(RESET)
                .about("Give the administrator a new password and remove two-factor login")
                .arg(
                    Arg::new("password")
                        .long("password")
                        .help("Other users of this computer can see it. Leave it out to be asked"),
                ),
        )
}

fn read_settings() -> Result<Settings, String> {
    let variable = |name: &str| std::env::var(name).ok();
    Settings::read(variable, perigee_net::has_module_for_amneziawg)
        .map_err(|error| error.to_string())
}

fn open_store(settings: &Settings) -> Result<Store, Failure> {
    Ok(start::open_store(settings)?)
}

fn list_clients(settings: &Settings) -> Result<(), Failure> {
    let clients = open_store(settings)?.read(|tables| tables.clients().all())?;
    let output = if clients.is_empty() {
        "No clients found".to_owned()
    } else {
        table(&clients)
    };
    show(output).map_err(Failure::internal)
}

fn table(clients: &[SavedClient]) -> String {
    let row = |id: &str, enabled: &str, public_key: &str, name: &str| {
        format!("{id:>6}  {enabled:<7}  {public_key:<44}  {name}")
    };
    let rows = clients.iter().map(|saved| {
        let client = &saved.client;
        let enabled = if client.enabled { "yes" } else { "no" };
        // Older versions allowed any character, even those that control a terminal.
        let name: String = client.name.escape_debug().collect();
        row(&client.id.0.to_string(), enabled, &client.public_key, &name)
    });
    let header = row("id", "enabled", "public key", "name");
    let rows: Vec<_> = [header].into_iter().chain(rows).collect();
    rows.join("\n")
}

fn show_qr_code(settings: &Settings, id: ClientId, ipv6: bool) -> Result<(), Failure> {
    let options = ConfigOptions {
        ipv6,
        ..settings.config_options()
    };
    let configuration = open_store(settings)?.read(|tables| {
        let client = tables.clients().get(id)?;
        let client = client
            .ok_or_else(|| Failure::internal(format!("Client with ID {} not found", id.0)))?;
        provisioning::write(tables, client.client, options)
    })?;
    let image = provisioning::qr_code_for_terminal(configuration.for_qr_code()?)?;
    show(image.expose()).map_err(Failure::internal)
}

/// The way back in for whoever lost the password or the authenticator app.
fn reset_administrator(settings: &Settings, password: Option<Secret>) -> Result<(), Failure> {
    let password = match password {
        Some(password) => password,
        None => ask_for_password().map_err(Failure::internal)?,
    };
    let text = password.expose();
    let form = json!({
        "currentPassword": null, "newPassword": text, "confirmPassword": text,
    });
    let form = PasswordChange::parse(&form)
        .map_err(|_| Failure::internal("Password must be at least 12 characters long"))?;
    let applicant = Applicant::known(Ipv4Addr::LOCALHOST.into());
    let hash = Passwords::default().hash(&form.new, applicant)?;
    let user = open_store(settings)?.change(|tables| {
        let users = tables.users();
        let user = users.get(FIRST_USER)?;
        let user = user.ok_or_else(|| Failure::internal("There is no administrator yet"))?;
        users.update_password(user.id, &hash)?;
        users.remove_two_factor(user.id)?;
        users.update_oauth(user.id, None)?;
        tables.used_codes().forget(user.id)?;
        tables.sessions().end_all(user.id, None)?;
        tables.known_devices().forget_all(user.id, None)?;
        tables.security_log().add(&SecurityEvent {
            happened_at: Timestamp::now(),
            kind: "password-reset".to_owned(),
            is_failure: false,
            detail: None,
            username: Some(user.username.clone()),
            address: "terminal".to_owned(),
        })?;
        Ok::<_, Failure>(user)
    })?;
    show(after_reset(&user)).map_err(Failure::internal)
}

/// An intruder may have left a way back in, which only the administrator can
/// recognize.
fn after_reset(user: &User) -> String {
    let username = user.username.escape_debug();
    let account = user.oauth.as_ref().map(|account| {
        let provider = provider_id(account.provider);
        format!("The linked {provider} account was removed")
    });
    let email = user.email.as_ref().map(|email| {
        let email = email.escape_debug();
        format!("Check that this email address is yours: {email}")
    });
    let lines = [
        Some(format!("{username} can now log in with the new password")),
        account,
        email,
    ];
    let lines: Vec<_> = lines.into_iter().flatten().collect();
    lines.join("\n")
}

fn ask_for_password() -> io::Result<Secret> {
    let mut output = io::stdout().lock();
    write!(output, "Please enter a new password: ")?;
    output.flush()?;
    let mut line = zeroize::Zeroizing::new(String::new());
    io::stdin().lock().read_line(&mut line)?;
    Ok(Secret::new(line.trim_end_matches(['\r', '\n'])))
}

fn show(text: impl Display) -> Result<(), String> {
    writeln!(io::stdout(), "{text}").map_err(|error| error.to_string())
}
