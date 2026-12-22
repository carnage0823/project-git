use std::time::Duration;

use branchboard_core::{Error, ErrorKind, Result};
use serde::{Deserialize, Serialize};
use ureq::Agent;
use ureq::Body;
use ureq::http::Response;

/// The few parts of GitHub's web interface that this app needs.
pub struct GitHub {
    agent: Agent,
    site: String,
    api: String,
    client_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Person {
    pub id: u64,
    pub login: String,
    pub name: Option<String>,
}

/// A browser sign-in that has been started.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignIn {
    /// Secret. Kept by the shell and never sent to the window.
    pub device_code: String,
    /// What the person types on GitHub's page.
    pub user_code: String,
    pub verification_uri: String,
    /// Seconds to wait between checks.
    pub interval: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInProgress {
    Waiting { interval: u64 },
    Done { token: String },
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: Option<String>,
    error: Option<String>,
    interval: Option<u64>,
}

impl GitHub {
    /// Browser sign-in needs the ID of an app registered with GitHub. Without one, only
    /// tokens can be used.
    pub fn new(client_id: Option<&str>) -> Self {
        Self::at("https://github.com", "https://api.github.com", client_id)
    }

    pub(crate) fn at(site: &str, api: &str, client_id: Option<&str>) -> Self {
        let agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .user_agent("Branchboard")
            .build()
            .into();
        Self { agent, site: site.into(), api: api.into(), client_id: client_id.map(Into::into) }
    }

    pub fn has_browser_sign_in(&self) -> bool {
        self.client_id.is_some()
    }

    pub fn start_sign_in(&self) -> Result<SignIn> {
        let answer = self
            .agent
            .post(format!("{}/login/device/code", self.site))
            .header("Accept", "application/json")
            .send_form([("client_id", self.client_id()?), ("scope", "repo workflow")]);
        read(answer.map_err(offline)?)
    }

    /// Checks once whether the person has finished signing in.
    pub fn check_sign_in(&self, sign_in: &SignIn) -> Result<SignInProgress> {
        let answer = self
            .agent
            .post(format!("{}/login/oauth/access_token", self.site))
            .header("Accept", "application/json")
            .send_form([
                ("client_id", self.client_id()?),
                ("device_code", &sign_in.device_code),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ]);
        let answer: TokenAnswer = read(answer.map_err(offline)?)?;
        if let Some(token) = answer.access_token {
            return Ok(SignInProgress::Done { token });
        }
        match answer.error.as_deref() {
            Some("authorization_pending" | "slow_down") => Ok(SignInProgress::Waiting {
                interval: answer.interval.unwrap_or(sign_in.interval),
            }),
            Some("access_denied") => Err(refused("The sign-in was cancelled on GitHub.")),
            Some("expired_token") => Err(refused("The code ran out. Start signing in again.")),
            _ => Err(refused("GitHub did not accept the sign-in.")),
        }
    }

    pub(crate) fn person(&self, token: &str) -> Result<Person> {
        // Anything else could not be sent as a header, and is certainly not a token.
        if token.is_empty() || !token.chars().all(|c| c.is_ascii_graphic()) {
            return Err(refused("That doesn't look like a GitHub token."));
        }
        read(self.get(token, "/user")?)
    }

    /// GitHub answers "not found" both for private projects and for ones that don't exist.
    pub(crate) fn can_see(&self, token: &str, project: &str) -> Result<bool> {
        let answer = self.get(token, &format!("/repos/{project}"))?;
        match answer.status().as_u16() {
            200 => Ok(true),
            403 | 404 => Ok(false),
            _ => read::<serde_json::Value>(answer).map(|_| false),
        }
    }

    pub(crate) fn make_project(&self, token: &str, name: &str, private: bool) -> Result<()> {
        let answer = self
            .agent
            .post(format!("{}/user/repos", self.api))
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {token}"))
            .send_json(serde_json::json!({ "name": name, "private": private }))
            .map_err(offline)?;
        match answer.status().as_u16() {
            201 => Ok(()),
            422 => Err(Error::new(
                ErrorKind::InvalidInput,
                format!(
                    "GitHub did not accept “{name}”. You may already have a project with that name there."
                ),
            )),
            403 | 404 => Err(Error::new(
                ErrorKind::NoAccess,
                "This account's token may not make projects. Sign in again with a token that has the “repo” permission.",
            )),
            _ => read::<serde_json::Value>(answer).map(|_| ()),
        }
    }

    fn get(&self, token: &str, path: &str) -> Result<Response<Body>> {
        self.agent
            .get(format!("{}{path}", self.api))
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {token}"))
            .call()
            .map_err(offline)
    }

    fn client_id(&self) -> Result<&str> {
        self.client_id.as_deref().ok_or_else(|| {
            refused(
                "Signing in through the browser isn't set up in this version. Use a token instead.",
            )
        })
    }
}

fn read<T: serde::de::DeserializeOwned>(mut answer: Response<Body>) -> Result<T> {
    match answer.status().as_u16() {
        200 => answer.body_mut().read_json().map_err(|error| {
            // The answer itself may hold a token, so describe only the failure.
            Error::new(ErrorKind::Offline, "GitHub answered in a way this app doesn't understand.")
                .with_detail(&error.to_string())
        }),
        401 => Err(refused("GitHub did not accept this sign-in. It may have expired.")),
        403 | 429 => {
            Err(refused("GitHub refused, perhaps because of too many requests. Try again later."))
        }
        status => {
            Err(Error::new(ErrorKind::Offline, "GitHub is having problems. Try again later.")
                .with_detail(&format!("status {status}")))
        }
    }
}

fn refused(message: &str) -> Error {
    Error::new(ErrorKind::SignedOut, message)
}

fn offline(error: ureq::Error) -> Error {
    Error::new(ErrorKind::Offline, "GitHub could not be reached. Check your internet connection.")
        .with_detail(&error.to_string())
}
