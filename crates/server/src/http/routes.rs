//! Every address of the API and who may use it.

use axum::http::{Method, StatusCode};
use perigee_core::{
    form::{
        AccountSetup, ClientBulk, ClientChoice, ClientCreate, ClientPublicKeyChange, ClientQuery,
        ClientUpdate, Confirmation, DefaultsUpdate, Form, GeneralUpdate, HooksUpdate,
        InterfaceUpdate, KeyModeChange, LegacyImport, Login, PasswordChange, Profile, ServerSetup,
        SubnetUpdate, TwoFactorCode, TwoFactorRequest,
    },
    model::ClientId,
};
use perigee_store::{SessionId, SettingsGroup, SetupStep};
use serde_json::json;

use super::{answer::Answer, call::Call, cookie::Cookie, download::attachment, views};
use crate::{
    failure::{Failure, refuse},
    security::{
        log::{self, Success},
        two_factor,
    },
    service::{
        account, clients, login,
        login::SecondFactor,
        metrics::{self, Format, Metrics},
        oauth,
        oauth_attempt::Purpose,
        provisioning, server,
        session::{self, Administrator, SignedIn},
        setup, system, tunnel,
    },
};

type Answered = Result<Answer, Failure>;

/// Who may use a route. The functions of the more private kinds need a proof
/// that only a successful check creates.
#[derive(Clone, Copy)]
pub enum Handler {
    Everyone(fn(&Call) -> Answered),
    SignedIn(fn(&Call, &SignedIn) -> Answered),
    Administrator(fn(&Call, &Administrator) -> Answered),
    /// An administrator, and only until the setup is done.
    ServerSetup(fn(&Call, &Administrator) -> Answered),
    /// Monitoring programs, which have a password of their own.
    Metrics(Format, fn(&Metrics) -> Answered),
}

pub struct Route {
    pub method: Method,
    pub path: &'static str,
    pub handler: Handler,
}

/// All connections together must not fill the memory.
const LARGEST_FORM_OF_STRANGERS: usize = 16 * 1024;
const LARGEST_FORM: usize = 256 * 1024;
const LARGEST_BACKUP: usize = 2 * 1024 * 1024;

const fn route(method: Method, path: &'static str, handler: Handler) -> Route {
    Route {
        method,
        path,
        handler,
    }
}

const GET: Method = Method::GET;
const POST: Method = Method::POST;
const PUT: Method = Method::PUT;
const DELETE: Method = Method::DELETE;

pub static ROUTES: &[Route] = {
    use Handler::{Administrator, Everyone, Metrics, ServerSetup, SignedIn};
    &[
        route(GET, "/api/information", Everyone(information)),
        route(GET, "/api/tunnel", SignedIn(tunnel)),
        route(GET, "/api/session", Everyone(who_am_i)),
        route(DELETE, "/api/session", Everyone(log_out)),
        route(GET, "/api/auth/methods", Everyone(login_methods)),
        route(POST, "/api/auth/password", Everyone(log_in)),
        route(POST, "/api/auth/verify-2fa", Everyone(finish_login)),
        route(GET, "/api/auth/pending", Everyone(unfinished_login)),
        route(POST, "/api/auth/cancel", Everyone(cancel_login)),
        route(POST, "/api/auth/unlink", SignedIn(unlink_oauth)),
        route(GET, "/api/auth/{provider}", Everyone(start_oauth)),
        route(GET, "/api/auth/{provider}/callback", Everyone(finish_oauth)),
        route(GET, "/api/auth/{provider}/link", SignedIn(link_oauth)),
        route(POST, "/api/me", SignedIn(update_profile)),
        route(POST, "/api/me/confirm", SignedIn(confirm)),
        route(POST, "/api/me/password", SignedIn(change_password)),
        route(POST, "/api/me/totp", SignedIn(change_two_factor)),
        route(GET, "/api/me/warnings", SignedIn(warnings)),
        route(GET, "/api/me/sessions", SignedIn(sessions)),
        route(DELETE, "/api/me/sessions", SignedIn(end_other_sessions)),
        route(
            DELETE,
            "/api/me/sessions/{sessionId}",
            SignedIn(end_session),
        ),
        route(GET, "/api/client", SignedIn(list_clients)),
        route(POST, "/api/client", SignedIn(create_client)),
        route(GET, "/api/client/overview", SignedIn(client_overview)),
        route(POST, "/api/client/bulk", SignedIn(change_clients)),
        route(GET, "/api/client/{clientId}", SignedIn(read_client)),
        route(POST, "/api/client/{clientId}", SignedIn(update_client)),
        route(DELETE, "/api/client/{clientId}", SignedIn(delete_client)),
        route(
            GET,
            "/api/client/{clientId}/configuration",
            SignedIn(download),
        ),
        route(GET, "/api/client/{clientId}/qrcode.svg", SignedIn(qr_code)),
        route(
            POST,
            "/api/client/{clientId}/enable",
            SignedIn(enable_client),
        ),
        route(
            POST,
            "/api/client/{clientId}/disable",
            SignedIn(disable_client),
        ),
        route(
            POST,
            "/api/client/{clientId}/generateOneTimeLink",
            SignedIn(create_one_time_link),
        ),
        route(
            POST,
            "/api/client/{clientId}/rotateKeyPair",
            SignedIn(rotate_keys),
        ),
        route(
            PUT,
            "/api/client/{clientId}/keyMode",
            SignedIn(change_key_mode),
        ),
        route(
            PUT,
            "/api/client/{clientId}/publicKey",
            SignedIn(replace_public_key),
        ),
        route(
            POST,
            "/api/client/{clientId}/preSharedKey",
            SignedIn(create_pre_shared_key),
        ),
        route(
            DELETE,
            "/api/client/{clientId}/preSharedKey",
            SignedIn(remove_pre_shared_key),
        ),
        route(GET, "/api/admin/general", Administrator(general)),
        route(POST, "/api/admin/general", Administrator(update_general)),
        route(GET, "/api/admin/hooks", Administrator(hooks)),
        route(POST, "/api/admin/hooks", Administrator(update_hooks)),
        route(GET, "/api/admin/interface", Administrator(interface)),
        route(
            POST,
            "/api/admin/interface",
            Administrator(update_interface),
        ),
        route(
            POST,
            "/api/admin/interface/cidr",
            Administrator(update_subnets),
        ),
        route(POST, "/api/admin/interface/restart", Administrator(restart)),
        route(GET, "/api/admin/ip-info", Administrator(suggested_hosts)),
        route(GET, "/api/admin/userconfig", Administrator(defaults)),
        route(
            POST,
            "/api/admin/userconfig",
            Administrator(update_defaults),
        ),
        route(
            GET,
            "/api/admin/security-events",
            Administrator(security_events),
        ),
        route(GET, "/api/setup/status", Everyone(setup_status)),
        route(POST, "/api/setup/2", Everyone(create_administrator)),
        route(GET, "/api/setup/4", ServerSetup(suggested_hosts)),
        route(POST, "/api/setup/4", ServerSetup(configure_server)),
        route(POST, "/api/setup/migrate", ServerSetup(import)),
        route(GET, "/cnf/{oneTimeLink}", Everyone(redeem_one_time_link)),
        route(GET, "/metrics/json", Metrics(Format::Json, metrics_as_json)),
        route(
            GET,
            "/metrics/prometheus",
            Metrics(Format::Prometheus, metrics_for_prometheus),
        ),
    ]
};

/// Answers a complete request from someone who may ask.
pub type Admission = Box<dyn FnOnce(&Call) -> Answered + Send>;

impl Route {
    /// Decides from the head of a request alone, so strangers cannot make us
    /// read what we would not accept from them.
    pub fn admit(&'static self, call: &Call) -> Result<Admission, Failure> {
        call.ensure_same_site()?;
        Ok(match self.handler {
            Handler::Everyone(handle) => Box::new(handle),
            Handler::SignedIn(handle) => {
                let me = session::authenticate(call)?;
                Box::new(move |call| handle(call, &me.recheck(call)?))
            }
            Handler::Administrator(handle) => {
                let administrator = session::authenticate(call)?.into_administrator()?;
                Box::new(move |call| self.recorded(call, &administrator.recheck(call)?, handle))
            }
            Handler::ServerSetup(handle) => {
                let administrator = session::authenticate_session(call)?.into_administrator()?;
                ensure_server_setup(call)?;
                Box::new(move |call| {
                    ensure_server_setup(call)?;
                    self.recorded(call, &administrator.recheck(call)?, handle)
                })
            }
            Handler::Metrics(format, handle) => {
                metrics::ensure_allowed(call, format)?;
                Box::new(move |call| handle(&metrics::read(call)?))
            }
        })
    }

    pub fn largest_body(&self) -> usize {
        if self.method == GET {
            return 0;
        }
        match self.handler {
            Handler::Everyone(_) => LARGEST_FORM_OF_STRANGERS,
            Handler::ServerSetup(_) => LARGEST_BACKUP,
            _ => LARGEST_FORM,
        }
    }
}

fn ensure_server_setup(call: &Call) -> Result<(), Failure> {
    call.panel
        .read(|tables| setup::ensure_step(tables, SetupStep::ConfigureServer))
}

impl Route {
    /// Every change of the settings ends up in the security log. A change that
    /// the tunnel could not follow is saved too, and therefore also counts.
    fn recorded(
        &self,
        call: &Call,
        administrator: &Administrator,
        handle: fn(&Call, &Administrator) -> Answered,
    ) -> Answered {
        let answered = handle(call, administrator);
        let is_rejected = matches!(
            &answered,
            Err(Failure::Refused(refusal)) if refusal.status.is_client_error()
        );
        if !self.method.is_safe() && !is_rejected {
            let user = administrator.signed_in().user();
            let settings = self.path.trim_start_matches("/api/");
            let change = Success::SettingsChange(settings);
            call.panel
                .save(|tables| log::record(call, tables, user, change))?;
        }
        answered
    }
}

fn information(call: &Call) -> Answered {
    let information = system::information(call)?;
    Answer::json(&views::information(&information, &call.panel.settings))
}

fn tunnel(call: &Call, me: &SignedIn) -> Answered {
    Answer::json(&views::tunnel(&tunnel::condition(call, me)?))
}

fn who_am_i(call: &Call) -> Answered {
    let me = session::authenticate_session(call)?;
    Answer::json(&views::user(me.user()))
}

fn log_out(call: &Call) -> Answered {
    Ok(Answer::success()?.with_cookies([session::end(call)?]))
}

fn login_methods(call: &Call) -> Answered {
    Answer::json(&views::login_methods(&call.panel.settings))
}

fn log_in(call: &Call) -> Answered {
    let progress = login::with_password(call, &call.body::<Login>()?)?;
    let status = if progress.needs_second_factor {
        "TOTP_REQUIRED"
    } else {
        "success"
    };
    Ok(Answer::json(&json!({ "status": status }))?.with_cookies(progress.cookies))
}

fn finish_login(call: &Call) -> Answered {
    let (status, cookies) = match login::with_second_factor(call, &call.body::<TwoFactorCode>()?)? {
        SecondFactor::Correct(cookies) => ("success", cookies),
        SecondFactor::Wrong => ("INVALID_TOTP_CODE", Vec::new()),
        SecondFactor::TooLate(cookies) => ("PENDING_LOGIN_EXPIRED", cookies),
    };
    Ok(Answer::json(&json!({ "status": status }))?.with_cookies(cookies))
}

fn unfinished_login(call: &Call) -> Answered {
    let kind = match login::unfinished(call)? {
        login::Method::Password => "password",
        login::Method::OAuth => "oauth",
    };
    Answer::json(&json!({ "type": kind }))
}

fn cancel_login(call: &Call) -> Answered {
    Ok(Answer::success()?.with_cookies([login::cancel(call)?]))
}

fn unlink_oauth(call: &Call, me: &SignedIn) -> Answered {
    account::unlink_oauth(call, me)?;
    Answer::success()
}

/// With `link`, the visitor wants to connect the account they are using.
fn start_oauth(call: &Call) -> Answered {
    let wants_link = call
        .query_value("link")
        .is_some_and(|link| !link.is_empty());
    let purpose = if wants_link {
        call.ensure_opened_from_our_pages()?;
        let me = session::authenticate_session(call)?;
        me.ensure_confirmed(call)?;
        Purpose::Link(me.user().id)
    } else {
        Purpose::Login
    };
    let departure = oauth::depart(call, purpose)?;
    Ok(Answer::redirect(&departure.address)?.with_cookies([departure.cookie]))
}

fn finish_oauth(call: &Call) -> Answered {
    let progress = oauth::sign_in(call)?;
    let next = if progress.needs_second_factor {
        "/login/2fa"
    } else {
        "/"
    };
    let forget = Cookie::OAuthAttempt.remove(call.panel.settings.insecure)?;
    let cookies = progress.cookies.into_iter().chain([forget]);
    Ok(Answer::redirect(next)?.with_cookies(cookies))
}

fn link_oauth(call: &Call, me: &SignedIn) -> Answered {
    oauth::link(call, me)?;
    let forget = Cookie::OAuthAttempt.remove(call.panel.settings.insecure)?;
    Ok(Answer::redirect("/me")?.with_cookies([forget]))
}

fn update_profile(call: &Call, me: &SignedIn) -> Answered {
    account::update_profile(call, me, &call.body::<Profile>()?)?;
    Answer::success()
}

fn confirm(call: &Call, me: &SignedIn) -> Answered {
    account::confirm(call, me, &call.body::<Confirmation>()?.password)?;
    Answer::success()
}

fn change_password(call: &Call, me: &SignedIn) -> Answered {
    let session = account::change_password(call, me, &call.body::<PasswordChange>()?)?;
    Ok(Answer::success()?.with_cookies(session))
}

fn change_two_factor(call: &Call, me: &SignedIn) -> Answered {
    let (kind, session) = match call.body::<TwoFactorRequest>()? {
        TwoFactorRequest::Prepare => {
            let key = account::prepare_two_factor(call, me)?;
            let address = two_factor::setup_address(&me.user().username, &key);
            return Answer::json(&json!({
                "success": true,
                "type": "setup",
                "key": key.expose(),
                "uri": address.expose(),
                "qrCode": provisioning::qr_code_as_svg(&address)?.expose(),
            }));
        }
        TwoFactorRequest::Enable { code } => {
            ("created", account::enable_two_factor(call, me, &code)?)
        }
        TwoFactorRequest::Disable { password } => {
            ("deleted", account::disable_two_factor(call, me, &password)?)
        }
    };
    let answer = Answer::json(&json!({ "success": true, "type": kind }))?;
    Ok(answer.with_cookies(session))
}

fn warnings(call: &Call, me: &SignedIn) -> Answered {
    let wrong_codes = log::wrong_codes(call, me.user())?;
    Answer::json(&json!({ "wrongCodes": wrong_codes }))
}

fn sessions(call: &Call, me: &SignedIn) -> Answered {
    let current = me.session().map(|session| session.id);
    Answer::json(&views::sessions(&account::sessions(call, me)?, current))
}

fn end_other_sessions(call: &Call, me: &SignedIn) -> Answered {
    account::end_other_sessions(call, me)?;
    Answer::success()
}

fn end_session(call: &Call, me: &SignedIn) -> Answered {
    let id = call.path_value("sessionId").parse();
    let id = id.map_err(|_| refuse(StatusCode::NOT_FOUND, "Session not found"))?;
    account::end_session(call, me, SessionId(id))?;
    Answer::success()
}

fn list_clients(call: &Call, me: &SignedIn) -> Answered {
    let overview = clients::list(call, me, &call.query::<ClientQuery>()?)?;
    let interface = call.panel.settings.interface.as_str();
    Answer::json(&views::client_list(&overview, interface))
}

fn client_overview(call: &Call, me: &SignedIn) -> Answered {
    Answer::json(&views::client_overview(&clients::overview(call, me)?))
}

fn create_client(call: &Call, me: &SignedIn) -> Answered {
    let id = clients::create(call, me, &call.body::<ClientCreate>()?)?;
    Answer::json(&json!({ "success": true, "clientId": id.0 }))
}

fn change_clients(call: &Call, me: &SignedIn) -> Answered {
    let count = clients::change_several(call, me, &call.body::<ClientBulk>()?)?;
    Answer::json(&json!({ "success": true, "count": count }))
}

fn chosen_client(call: &Call) -> Result<ClientId, Failure> {
    Ok(call.path::<ClientChoice>()?.client)
}

fn read_client(call: &Call, me: &SignedIn) -> Answered {
    let (client, status) = clients::read(call, me, chosen_client(call)?)?;
    let interface = call.panel.settings.interface.as_str();
    Answer::json(&views::client_details(&client, status.as_ref(), interface))
}

fn update_client(call: &Call, me: &SignedIn) -> Answered {
    let id = chosen_client(call)?;
    clients::update(call, me, id, &call.body::<ClientUpdate>()?)?;
    Answer::success()
}

fn delete_client(call: &Call, me: &SignedIn) -> Answered {
    clients::delete(call, me, chosen_client(call)?)?;
    Answer::success()
}

fn enable_client(call: &Call, me: &SignedIn) -> Answered {
    clients::enable(call, me, chosen_client(call)?)?;
    Answer::success()
}

fn disable_client(call: &Call, me: &SignedIn) -> Answered {
    clients::disable(call, me, chosen_client(call)?)?;
    Answer::success()
}

fn rotate_keys(call: &Call, me: &SignedIn) -> Answered {
    clients::rotate_keys(call, me, chosen_client(call)?)?;
    Answer::success()
}

fn replace_public_key(call: &Call, me: &SignedIn) -> Answered {
    let id = chosen_client(call)?;
    clients::replace_public_key(call, me, id, &call.body::<ClientPublicKeyChange>()?)?;
    Answer::success()
}

fn change_key_mode(call: &Call, me: &SignedIn) -> Answered {
    let id = chosen_client(call)?;
    clients::change_key_mode(call, me, id, &call.body::<KeyModeChange>()?)?;
    Answer::success()
}

fn create_pre_shared_key(call: &Call, me: &SignedIn) -> Answered {
    clients::create_pre_shared_key(call, me, chosen_client(call)?)?;
    Answer::success()
}

fn remove_pre_shared_key(call: &Call, me: &SignedIn) -> Answered {
    clients::remove_pre_shared_key(call, me, chosen_client(call)?)?;
    Answer::success()
}

fn download(call: &Call, me: &SignedIn) -> Answered {
    let configuration = provisioning::configuration(call, me, chosen_client(call)?)?;
    as_file(&configuration)
}

fn as_file(configuration: &provisioning::Configuration) -> Answered {
    let disposition = attachment(&configuration.client)?;
    Ok(Answer::download(&configuration.contents, disposition))
}

fn qr_code(call: &Call, me: &SignedIn) -> Answered {
    let configuration = provisioning::configuration(call, me, chosen_client(call)?)?;
    Ok(Answer::svg(&provisioning::qr_code_as_svg(
        configuration.for_qr_code()?,
    )?))
}

fn create_one_time_link(call: &Call, me: &SignedIn) -> Answered {
    let link = provisioning::create_one_time_link(call, me, chosen_client(call)?)?;
    Answer::json(&json!({
        "success": true,
        "oneTimeLink": link.token.expose(),
        "expiresAt": link.expires_at,
    }))
}

fn redeem_one_time_link(call: &Call) -> Answered {
    let token = call.path_value("oneTimeLink");
    as_file(&provisioning::redeem_one_time_link(call, token)?)
}

fn general(call: &Call, _: &Administrator) -> Answered {
    let (session_timeout, metrics) = call.panel.read(|tables| {
        let general = tables.general();
        Ok::<_, Failure>((general.session_timeout()?, general.metrics()?))
    })?;
    Answer::json(&views::general(session_timeout, &metrics))
}

fn update_general(call: &Call, administrator: &Administrator) -> Answered {
    server::update_general(call, administrator, &call.body::<GeneralUpdate>()?)?;
    Answer::success()
}

fn hooks(call: &Call, _: &Administrator) -> Answered {
    let (hooks, times) = call.panel.read(|tables| {
        let interfaces = tables.interfaces();
        Ok::<_, Failure>((interfaces.hooks()?, interfaces.times(SettingsGroup::Hooks)?))
    })?;
    let settings = &call.panel.settings;
    let interface = settings.interface.as_str();
    let are_locked = settings.hooks_are_locked;
    Answer::json(&views::hooks(interface, &hooks, &times, are_locked))
}

fn update_hooks(call: &Call, administrator: &Administrator) -> Answered {
    server::update_hooks(call, administrator, &call.body::<HooksUpdate>()?.hooks)?;
    Answer::success()
}

fn interface(call: &Call, _: &Administrator) -> Answered {
    let (interface, times) = call.panel.read(|tables| {
        let interfaces = tables.interfaces();
        let times = interfaces.times(SettingsGroup::Interface)?;
        Ok::<_, Failure>((interfaces.get()?, times))
    })?;
    let needs_restart = call.panel.needs_restart(&interface);
    Answer::json(&views::interface(&interface, &times, needs_restart))
}

fn update_interface(call: &Call, administrator: &Administrator) -> Answered {
    let parse = if call.panel.settings.ipv6 {
        InterfaceUpdate::parse_with_ipv6
    } else {
        InterfaceUpdate::parse
    };
    server::update_interface(call, administrator, &call.body_with(parse)?)?;
    Answer::success()
}

fn update_subnets(call: &Call, administrator: &Administrator) -> Answered {
    server::stage_subnets(call, administrator, &call.body::<SubnetUpdate>()?)?;
    Answer::success()
}

fn restart(call: &Call, administrator: &Administrator) -> Answered {
    server::restart(call, administrator)?;
    Answer::success()
}

fn suggested_hosts(call: &Call, _: &Administrator) -> Answered {
    Answer::json(&views::suggestions(&system::suggested_hosts(call)))
}

fn defaults(call: &Call, _: &Administrator) -> Answered {
    let (defaults, times) = call.panel.read(|tables| {
        let interfaces = tables.interfaces();
        let times = interfaces.times(SettingsGroup::Defaults)?;
        Ok::<_, Failure>((interfaces.defaults()?, times))
    })?;
    let interface = call.panel.settings.interface.as_str();
    Answer::json(&views::defaults(interface, &defaults, &times))
}

fn update_defaults(call: &Call, administrator: &Administrator) -> Answered {
    server::update_defaults(call, administrator, &call.body::<DefaultsUpdate>()?)?;
    Answer::success()
}

fn security_events(call: &Call, administrator: &Administrator) -> Answered {
    let events = server::security_events(call, administrator)?;
    Answer::json(&views::security_events(&events))
}

fn setup_status(call: &Call) -> Answered {
    let step = call.panel.read(|tables| tables.general().setup_step())?;
    Answer::json(&views::setup_status(step))
}

/// Whoever comes first after the installation. Checked again when saving.
fn create_administrator(call: &Call) -> Answered {
    call.panel
        .read(|tables| setup::ensure_step(tables, SetupStep::CreateAdministrator))?;
    setup::create_administrator(call, &call.body::<AccountSetup>()?)?;
    Answer::success()
}

fn configure_server(call: &Call, administrator: &Administrator) -> Answered {
    setup::configure_server(call, administrator, &call.body::<ServerSetup>()?)?;
    Answer::success()
}

fn import(call: &Call, administrator: &Administrator) -> Answered {
    setup::import(call, administrator, &call.body::<LegacyImport>()?)?;
    Answer::success()
}

fn metrics_as_json(metrics: &Metrics) -> Answered {
    Answer::json(&views::metrics(metrics))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the table expects that any route may fail"
)]
fn metrics_for_prometheus(metrics: &Metrics) -> Answered {
    Ok(Answer::plain_text(metrics.for_prometheus()))
}
