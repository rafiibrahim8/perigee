//! Signing in with an account at Google, GitHub or an `OpenID Connect`
//! provider. The provider sends the visitor back with a code, and we ask the
//! provider directly who that is.

use axum::http::{HeaderValue, StatusCode};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use form_urlencoded::Serializer;
use jiff::SignedDuration;
use perigee_core::{
    model::{OAuthAccount, OAuthProvider, User},
    secret::Secret,
};
use perigee_store::{NewUser, SetupStep, Tables};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{
    id_token,
    login::{self, Method, Progress},
    oauth_attempt::{Attempt, Purpose},
    session::SignedIn,
};
use crate::{
    failure::{Failure, refuse},
    http::{
        call::Call,
        cookie::{Cookie, Lifetime},
    },
    outside::web::Question,
    security::{
        log::{self, Success},
        throttle::Target,
    },
    settings::{ProviderSettings, provider_id, provider_named},
};

const DESCRIPTION: &str = "/.well-known/openid-configuration";
/// Providers announce new keys long before they use them.
const DOCUMENTS_CHANGE_AFTER: SignedDuration = SignedDuration::from_mins(1);

/// Where to send the visitor, and the cookie that recognizes them afterwards.
#[derive(Debug)]
pub struct Departure {
    pub address: String,
    pub cookie: HeaderValue,
}

/// Someone at a provider, after the provider vouched for them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Person {
    account: OAuthAccount,
    email: String,
    username: String,
    name: String,
}

struct Endpoints {
    authorization: String,
    token: String,
    /// Absent for GitHub, which is not an `OpenID Connect` provider.
    openid: Option<OpenIdEndpoints>,
}

struct OpenIdEndpoints {
    issuer: String,
    keys: String,
    user: String,
}

pub fn depart(call: &Call, purpose: Purpose) -> Result<Departure, Failure> {
    let provider = provider_of(call)?;
    let endpoints = endpoints(call, provider)?;
    let seal = &call.panel.seal;
    let attempt = Attempt::new(provider.provider, purpose, call.now)?;
    let challenge = Sha256::digest(attempt.verifier(seal)?.expose());
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(challenge);
    let mut query = Serializer::new(String::new());
    query
        .append_pair("client_id", &provider.client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &return_address(call, provider, purpose))
        .append_pair("scope", scope(provider.provider))
        .append_pair("state", attempt.state(seal)?.expose())
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .extend_pairs(extra_parameters(provider.provider));
    if endpoints.openid.is_some() {
        query.append_pair("nonce", attempt.nonce(seal)?.expose());
    }
    let separator = if endpoints.authorization.contains('?') {
        '&'
    } else {
        '?'
    };
    let address = format!("{}{separator}{}", endpoints.authorization, query.finish());

    let insecure = call.panel.settings.insecure;
    let kept = attempt.to_cookie(seal)?;
    let cookie = Cookie::OAuthAttempt.write(&kept, Lifetime::UntilBrowserCloses, insecure)?;
    Ok(Departure { address, cookie })
}

pub fn sign_in(call: &Call) -> Result<Progress, Failure> {
    let person = returning_person(call, Purpose::Login)?;
    let user = call.panel.save(|tables| user_for(call, tables, &person))?;
    login::proceed(call, user, Method::OAuth, false)
}

pub fn link(call: &Call, me: &SignedIn) -> Result<(), Failure> {
    let id = me.user().id;
    let person = returning_person(call, Purpose::Link(id))?;
    call.panel.save(|tables| {
        let user = tables.users().get(id)?;
        if user.is_none_or(|user| user.oauth.is_some()) {
            let reason = "User already linked with an OAuth provider";
            return Err(refuse(StatusCode::CONFLICT, reason));
        }
        if tables.users().by_oauth(&person.account)?.is_some() {
            let reason = "OAuth account already linked with another user";
            return Err(refuse(StatusCode::CONFLICT, reason));
        }
        tables.users().update_oauth(id, Some(&person.account))?;
        Ok(log::record(
            call,
            tables,
            me.user(),
            Success::AccountLinked,
        )?)
    })
}

/// Finds the user by their provider account, then by their email address, and
/// else creates one if that is allowed.
fn user_for(call: &Call, tables: &Tables, person: &Person) -> Result<User, Failure> {
    let users = tables.users();
    if let Some(user) = users.by_oauth(&person.account)? {
        return Ok(user);
    }
    if let Some(user) = users.by_email(&person.email)? {
        if !user.enabled {
            return Err(refuse(StatusCode::UNAUTHORIZED, "User disabled"));
        }
        if user.oauth.is_some() {
            let reason = "User already linked with different account or provider";
            return Err(refuse(StatusCode::UNAUTHORIZED, reason));
        }
        users.update_oauth(user.id, Some(&person.account))?;
        log::record(call, tables, &user, Success::AccountLinked)?;
        return Ok(User {
            oauth: Some(person.account.clone()),
            ..user
        });
    }
    // Otherwise a stranger could become the first administrator.
    let is_set_up = tables.general().setup_step()? == SetupStep::Done;
    let role = call.panel.settings.oauth.registers_as;
    let role = role
        .filter(|_| is_set_up)
        .ok_or_else(|| refuse(StatusCode::UNAUTHORIZED, "Auto registration is disabled"))?;
    let id = users.insert(&NewUser {
        username: free_username(tables, &person.username)?,
        password_hash: None,
        email: Some(person.email.clone()),
        name: person.name.clone(),
        role,
        oauth: Some(person.account.clone()),
    })?;
    let created = users.get(id)?;
    created.ok_or_else(|| Failure::internal("the new user is missing"))
}

fn free_username(tables: &Tables, wanted: &str) -> Result<String, Failure> {
    let mut name = wanted.to_owned();
    let mut suffix = 0;
    while tables.users().by_username(&name)?.is_some() {
        suffix += 1;
        name = format!("{wanted}-{suffix}");
    }
    Ok(name)
}

/// Every attempt can come back once, whether signing in succeeds or not.
fn returning_person(call: &Call, purpose: Purpose) -> Result<Person, Failure> {
    let provider = provider_of(call)?;
    let missing = || refuse(StatusCode::BAD_REQUEST, "Missing OAuth State");
    let seal = &call.panel.seal;
    let kept = call.cookie(Cookie::OAuthAttempt).ok_or_else(missing)?;
    let attempt = Attempt::from_cookie(&kept, seal, call.now).ok_or_else(missing)?;
    let is_ours = attempt.provider == provider.provider && attempt.purpose == purpose;
    let state = call.query_value("state");
    if !is_ours || state.as_deref() != Some(attempt.state(seal)?.expose()) {
        return Err(refuse(StatusCode::BAD_REQUEST, "Invalid OAuth State"));
    }
    let visitor = [call.visitor_as_subject(Target::OAuth)];
    call.panel.throttle.check(&visitor, call.now)?;
    let _pass = call
        .panel
        .oauth_returns
        .enter(call.visitor)
        .ok_or_else(busy)?;
    let returned = &call.panel.returned_oauth_attempts;
    if !returned.use_now(attempt.as_text(), call.now) {
        return Err(missing());
    }
    let person = identify(call, provider, &attempt);
    if person.is_err() {
        // Every invented code costs the provider and us some work.
        call.panel.throttle.failed(&visitor, call.now);
    }
    person
}

fn identify(
    call: &Call,
    provider: &ProviderSettings,
    attempt: &Attempt,
) -> Result<Person, Failure> {
    let code = call.query_value("code").map(Secret::new);
    let code =
        code.ok_or_else(|| refuse(StatusCode::BAD_REQUEST, "The provider did not sign you in"))?;

    let endpoints = endpoints(call, provider)?;
    if let (Some(openid), Some(issuer)) = (&endpoints.openid, call.query_value("iss"))
        && issuer != openid.issuer
    {
        return Err(refuse(StatusCode::BAD_REQUEST, "Unexpected OAuth provider"));
    }
    let tokens = exchange(call, provider, &endpoints, attempt, code)?;
    let access_token = text(&tokens, "access_token").map(Secret::new);
    let access_token = access_token.ok_or_else(|| unusable(provider, "no access token"))?;
    let person = match &endpoints.openid {
        Some(openid) => {
            let id_token = text(&tokens, "id_token");
            let id_token = id_token.ok_or_else(|| unusable(provider, "no ID token"))?;
            openid_person(call, provider, openid, attempt, &id_token, access_token)?
        }
        None => github_person(call, provider, &access_token)?,
    };
    ensure_allowed_domain(call, &person.email)?;
    Ok(person)
}

fn exchange(
    call: &Call,
    provider: &ProviderSettings,
    endpoints: &Endpoints,
    attempt: &Attempt,
    code: Secret,
) -> Result<Value, Failure> {
    let return_address = return_address(call, provider, attempt.purpose);
    ask(
        call,
        provider,
        &Question {
            form: Some(vec![
                ("grant_type", Secret::new("authorization_code")),
                ("code", code),
                ("redirect_uri", Secret::new(return_address)),
                ("client_id", Secret::new(provider.client_id.as_str())),
                ("client_secret", provider.client_secret.clone()),
                ("code_verifier", attempt.verifier(&call.panel.seal)?),
            ]),
            ..Question::about(&endpoints.token)
        },
    )
}

fn openid_person(
    call: &Call,
    provider: &ProviderSettings,
    openid: &OpenIdEndpoints,
    attempt: &Attempt,
    id_token: &str,
    access_token: Secret,
) -> Result<Person, Failure> {
    let subject = id_token::subject(
        id_token,
        &id_token::Expected {
            issuer: &openid.issuer,
            audience: &provider.client_id,
            client_secret: &provider.client_secret,
            nonce: attempt.nonce(&call.panel.seal)?.expose(),
            now: call.now,
        },
        || document(call, provider, &openid.keys),
    )
    .map_err(|problem| unusable(provider, &problem))?;

    let user = ask(
        call,
        provider,
        &Question {
            bearer: Some(access_token),
            ..Question::about(&openid.user)
        },
    )?;
    if text(&user, "sub").as_deref() != Some(&subject) {
        return Err(unusable(provider, "the tokens belong to different users"));
    }
    let email =
        text(&user, "email").ok_or_else(|| refuse(StatusCode::BAD_REQUEST, "No email set"))?;
    // Some providers write this as a text.
    let is_verified = match user.get("email_verified") {
        Some(Value::Bool(is_verified)) => *is_verified,
        Some(Value::String(text)) => text == "true",
        _ => false,
    };
    if !is_verified {
        return Err(unverified());
    }
    Ok(Person {
        account: OAuthAccount {
            provider: provider.provider,
            subject,
        },
        username: text(&user, "preferred_username").unwrap_or_else(|| email.clone()),
        name: text(&user, "name").unwrap_or_else(|| "User".to_owned()),
        email,
    })
}

fn github_person(
    call: &Call,
    provider: &ProviderSettings,
    access_token: &Secret,
) -> Result<Person, Failure> {
    let ask_api = |path: &str| {
        let question = Question {
            bearer: Some(access_token.clone()),
            ..Question::about(format!("https://api.github.com/{path}"))
        };
        ask(call, provider, &question)
    };
    let user = ask_api("user")?;
    let id = user.get("id").and_then(Value::as_u64);
    let id = id.ok_or_else(|| unusable(provider, "no user"))?;
    let login = text(&user, "login").ok_or_else(|| unusable(provider, "no user name"))?;

    let emails = ask_api("user/emails")?;
    let is = |email: &Value, property| email.get(property).and_then(Value::as_bool) == Some(true);
    let verified = emails.as_array().into_iter().flatten();
    let verified: Vec<_> = verified.filter(|email| is(email, "verified")).collect();
    let public = text(&user, "email");
    let chosen = verified
        .iter()
        .find(|email| public.is_some() && text(email, "email") == public)
        .or_else(|| verified.iter().find(|email| is(email, "primary")));
    let email = chosen
        .and_then(|email| text(email, "email"))
        .ok_or_else(unverified)?;
    Ok(Person {
        account: OAuthAccount {
            provider: provider.provider,
            subject: id.to_string(),
        },
        name: text(&user, "name").unwrap_or_else(|| login.clone()),
        username: login,
        email,
    })
}

fn ensure_allowed_domain(call: &Call, email: &str) -> Result<(), Failure> {
    let domain = email.rsplit('@').next().unwrap_or_default();
    let allowed = &call.panel.settings.oauth.allowed_domains;
    let is_allowed = |domains: &Vec<String>| domains.iter().any(|allowed| allowed == domain);
    if allowed.as_ref().is_none_or(is_allowed) {
        Ok(())
    } else {
        Err(refuse(StatusCode::UNAUTHORIZED, "Email domain not allowed"))
    }
}

fn provider_of<'a>(call: &Call<'a>) -> Result<&'a ProviderSettings, Failure> {
    let provider = provider_named(call.path_value("provider"))
        .ok_or_else(|| refuse(StatusCode::BAD_REQUEST, "Invalid provider"))?;
    let mut providers = call.panel.settings.oauth.providers.iter();
    providers
        .find(|settings| settings.provider == provider)
        .ok_or_else(|| refuse(StatusCode::FORBIDDEN, "Provider is not enabled"))
}

fn endpoints(call: &Call, provider: &ProviderSettings) -> Result<Endpoints, Failure> {
    let server = provider.server.trim_end_matches('/');
    if provider.provider == OAuthProvider::GitHub {
        return Ok(Endpoints {
            authorization: format!("{server}/authorize"),
            token: format!("{server}/access_token"),
            openid: None,
        });
    }
    let address = if server.ends_with(DESCRIPTION) {
        server.to_owned()
    } else {
        format!("{server}{DESCRIPTION}")
    };
    let description = document(call, provider, &address)?;
    let find = |name: &str| {
        let value = text(&description, name).filter(|value| value.starts_with("https://"));
        value.ok_or_else(|| unusable(provider, &format!("no {name}")))
    };
    let issuer = find("issuer")?;
    let configured = server.trim_end_matches(DESCRIPTION);
    if issuer.trim_end_matches('/') != configured {
        return Err(unusable(provider, "it calls itself differently"));
    }
    Ok(Endpoints {
        authorization: find("authorization_endpoint")?,
        token: find("token_endpoint")?,
        openid: Some(OpenIdEndpoints {
            issuer,
            keys: find("jwks_uri")?,
            user: find("userinfo_endpoint")?,
        }),
    })
}

fn return_address(call: &Call, provider: &ProviderSettings, purpose: Purpose) -> String {
    let origin = call.site.origin();
    let provider = provider_id(provider.provider);
    let path = match purpose {
        Purpose::Login => "callback",
        Purpose::Link(_) => "link",
    };
    format!("{origin}/api/auth/{provider}/{path}")
}

fn scope(provider: OAuthProvider) -> &'static str {
    match provider {
        OAuthProvider::GitHub => "read:user user:email",
        OAuthProvider::Google | OAuthProvider::Oidc => "openid email profile",
    }
}

fn extra_parameters(provider: OAuthProvider) -> &'static [(&'static str, &'static str)] {
    match provider {
        OAuthProvider::Google => &[("access_type", "online"), ("prompt", "select_account")],
        OAuthProvider::GitHub => &[("allow_signup", "false"), ("prompt", "select_account")],
        OAuthProvider::Oidc => &[],
    }
}

fn ask(call: &Call, provider: &ProviderSettings, question: &Question) -> Result<Value, Failure> {
    let answer = call.panel.web.ask(question);
    answer.map_err(|error| unusable(provider, &error.to_string()))
}

/// Something that the provider publishes for everyone.
fn document(call: &Call, provider: &ProviderSettings, address: &str) -> Result<Value, Failure> {
    let known = call.panel.provider_documents.at(address);
    let document = known.get(call.now, || {
        let document = ask(call, provider, &Question::about(address)).ok()?;
        Some((document, DOCUMENTS_CHANGE_AFTER))
    });
    document.ok_or_else(|| {
        let reason = "The OAuth provider is not available. Try again in a moment.";
        refuse(StatusCode::SERVICE_UNAVAILABLE, reason)
    })
}

fn busy() -> Failure {
    let reason = "Too many logins at once. Try again in a moment.";
    refuse(StatusCode::SERVICE_UNAVAILABLE, reason)
}

fn text(value: &Value, name: &str) -> Option<String> {
    let text = value.get(name)?.as_str()?;
    (!text.is_empty()).then(|| text.to_owned())
}

/// The visitor cannot do anything about it, but the administrator can.
fn unusable(provider: &ProviderSettings, problem: &str) -> Failure {
    eprintln!("Signing in with {} failed: {problem}", provider.name);
    refuse(
        StatusCode::BAD_GATEWAY,
        "The OAuth provider gave an unusable answer",
    )
}

fn unverified() -> Failure {
    refuse(StatusCode::UNAUTHORIZED, "Email is not verified")
}
