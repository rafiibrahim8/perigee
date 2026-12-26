use std::time::Duration;

use perigee_core::secret::Secret;
use reqwest::{Client, RequestBuilder, header, redirect::Policy};
use serde_json::Value;
use thiserror::Error;
use tokio::runtime::Handle;

const LONGEST_WAIT: Duration = Duration::from_secs(5);
const LARGEST_ANSWER: usize = 1024 * 1024;

#[derive(Debug, Error)]
#[error("{0}")]
pub struct WebError(String);

impl WebError {
    pub fn new(problem: impl Into<String>) -> Self {
        Self(problem.into())
    }
}

#[derive(Debug, Clone)]
pub struct Question {
    pub address: String,
    pub bearer: Option<Secret>,
    /// Sent as a form if present.
    pub form: Option<Vec<(&'static str, Secret)>>,
}

impl Question {
    pub fn about(address: impl Into<String>) -> Self {
        Self {
            address: address.into(),
            bearer: None,
            form: None,
        }
    }
}

/// Asks web services that answer in JSON.
pub trait Web: Send + Sync {
    fn ask(&self, question: &Question) -> Result<Value, WebError>;
}

/// Only uses HTTPS, and never follows a service to another address.
pub struct Internet {
    client: Client,
    runtime: Handle,
}

impl Internet {
    pub fn new(runtime: Handle) -> Result<Self, WebError> {
        let client = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .timeout(LONGEST_WAIT)
            .user_agent("perigee")
            .build()
            .map_err(failed)?;
        Ok(Self { client, runtime })
    }

    fn request(&self, question: &Question) -> RequestBuilder {
        let request = match &question.form {
            None => self.client.get(&question.address),
            Some(fields) => {
                let mut form = form_urlencoded::Serializer::new(String::new());
                for (name, value) in fields {
                    form.append_pair(name, value.expose());
                }
                let kind = "application/x-www-form-urlencoded";
                self.client
                    .post(&question.address)
                    .header(header::CONTENT_TYPE, kind)
                    .body(form.finish())
            }
        };
        let request = request.header(header::ACCEPT, "application/json");
        match &question.bearer {
            Some(token) => request.bearer_auth(token.expose()),
            None => request,
        }
    }
}

impl Web for Internet {
    fn ask(&self, question: &Question) -> Result<Value, WebError> {
        self.runtime.block_on(async {
            let answer = self.request(question).send().await.map_err(failed)?;
            let mut answer = answer.error_for_status().map_err(failed)?;
            let mut body = Vec::new();
            while let Some(part) = answer.chunk().await.map_err(failed)? {
                if body.len() + part.len() > LARGEST_ANSWER {
                    return Err(WebError::new("the answer is too large"));
                }
                body.extend_from_slice(&part);
            }
            serde_json::from_slice(&body).map_err(|_| WebError::new("the answer is not JSON"))
        })
    }
}

/// Leaves out the address, which may hold a secret.
fn failed(error: reqwest::Error) -> WebError {
    let error = error.without_url();
    let causes = std::iter::successors(std::error::Error::source(&error), |cause| cause.source());
    let texts = causes.map(ToString::to_string);
    let texts: Vec<_> = std::iter::once(error.to_string()).chain(texts).collect();
    WebError::new(texts.join(": "))
}
