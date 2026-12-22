//! Talks to each AI provider in its own language.

use std::time::Duration;

use anthropic::types::beta::messages::{
    BetaEffortLevel, BetaFallbacksParam, BetaJsonOutputFormat, BetaMessageParam, BetaOutputConfig,
    BetaStopReason, MessageCreateParams,
};
use anthropic::types::models::ModelListParams;
use anthropic::{ApiErrorKind, CallError};
use branchboard_core::{Error, ErrorKind, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ureq::http::Response;
use ureq::{Agent, Body, RequestBuilder};

const MAX_TOKENS: i64 = 16_000;
const PATIENCE: Duration = Duration::from_secs(180);
/// This computer may first have to load the model.
const LOCAL_PATIENCE: Duration = Duration::from_secs(600);
/// How much the model has to keep in mind at once, in tokens. More takes more memory.
const LOCAL_ROOM: std::ops::RangeInclusive<usize> = 8_192..=65_536;
const LOCAL_ANSWER: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    Anthropic,
    OpenAi,
    Gemini,
    /// Ollama on this computer. It has no key.
    Local,
}

/// Where the providers are. Changed only by tests.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub anthropic: String,
    pub open_ai: String,
    pub gemini: String,
    pub local: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            anthropic: "https://api.anthropic.com".into(),
            open_ai: "https://api.openai.com".into(),
            gemini: "https://generativelanguage.googleapis.com".into(),
            local: "http://127.0.0.1:11434".into(),
        }
    }
}

pub(crate) struct Turn {
    pub from_person: bool,
    pub text: String,
}

/// One question, in terms that every provider understands.
pub(crate) struct Request<'a> {
    pub instructions: &'a str,
    pub turns: &'a [Turn],
    /// The answer is JSON of this shape.
    pub schema: &'a Value,
}

/// A provider together with a key for it.
pub(crate) struct Connection<'a> {
    pub provider: Provider,
    pub secret: &'a str,
    pub endpoints: &'a Endpoints,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Anthropic => "Anthropic",
            Self::OpenAi => "OpenAI",
            Self::Gemini => "Google Gemini",
            Self::Local => "Ollama",
        }
    }

    /// Recognises a key by how it starts.
    pub fn of_key(secret: &str) -> Option<Self> {
        if secret.starts_with("sk-ant-") {
            Some(Self::Anthropic)
        } else if secret.starts_with("sk-") {
            Some(Self::OpenAi)
        } else if secret.starts_with("AIza") {
            Some(Self::Gemini)
        } else {
            None
        }
    }

    /// Each provider's own recommendation for general use. The person can change it.
    pub(crate) fn usual_model(self) -> &'static str {
        match self {
            Self::Anthropic => "claude-opus-5-6",
            Self::OpenAi => "gpt-6.3-astra",
            Self::Gemini => "gemini-3.6-flash",
            // Whichever the person has downloaded.
            Self::Local => "",
        }
    }
}

impl Connection<'_> {
    /// The models this key can use. Sends nothing but the key, so it is also the test of one.
    pub fn models(&self) -> Result<Vec<String>> {
        match self.provider {
            Provider::Anthropic => self.claude(|client| async move {
                let mut pages = client.models().list(ModelListParams::new()).auto_pager();
                let mut models = Vec::new();
                while let Some(model) = pages.try_next().await? {
                    models.push(model.id.clone());
                }
                Ok(models)
            }),
            Provider::OpenAi => {
                let answer = self.read(self.get("/v1/models"))?;
                // The list also has models for pictures, sound and search.
                let other = ["image", "audio", "realtime", "transcribe", "tts", "search", "embed"];
                Ok(texts(&answer["data"], "id")
                    .filter(|id| id.starts_with("gpt-") && !other.iter().any(|x| id.contains(x)))
                    .map(Into::into)
                    .collect())
            }
            Provider::Gemini => {
                let answer = self.read(self.get("/v1beta/models?pageSize=1000"))?;
                let other = ["image", "tts", "audio", "live", "embedding", "robotics"];
                Ok(texts(&answer["models"], "name")
                    .filter_map(|name| name.strip_prefix("models/"))
                    .filter(|id| id.starts_with("gemini-") && !other.iter().any(|x| id.contains(x)))
                    .map(Into::into)
                    .collect())
            }
            Provider::Local => {
                let answer = self.read(self.get("/api/tags"))?;
                let models = answer["models"].as_array().into_iter().flatten();
                // Ollama also offers models that run on its own servers.
                Ok(models
                    .filter(|model| {
                        ["remote_host", "remote_model"]
                            .iter()
                            .all(|field| model[field].as_str().unwrap_or_default().is_empty())
                    })
                    .filter_map(|model| model["name"].as_str())
                    .filter(|name| !name.ends_with("cloud"))
                    .map(Into::into)
                    .collect())
            }
        }
    }

    pub fn ask(&self, model: &str, request: &Request) -> Result<String> {
        match self.provider {
            Provider::Anthropic => self.ask_claude(model, request),
            Provider::OpenAi => self.ask_open_ai(model, request),
            Provider::Gemini => self.ask_gemini(model, request),
            Provider::Local => self.ask_local(model, request),
        }
    }

    fn ask_claude(&self, model: &str, request: &Request) -> Result<String> {
        let turns = request.turns.iter().map(|turn| {
            if turn.from_person {
                BetaMessageParam::user(turn.text.clone())
            } else {
                BetaMessageParam::assistant(turn.text.clone())
            }
        });
        let turns: Vec<_> = turns.collect();
        let mut output =
            BetaOutputConfig::new().format(BetaJsonOutputFormat::new(request.schema.clone()));
        let mut params = MessageCreateParams::new(model, turns, MAX_TOKENS)
            .system(request.instructions.to_owned());
        // Older models refuse these two settings.
        let recent = ["claude-opus-5-", "claude-sonnet-5-", "claude-fable-5-"];
        if recent.iter().any(|start| model.starts_with(start)) {
            output = output.effort(BetaEffortLevel::Medium);
            // Lets Anthropic answer with another of its models if this one declines.
            params = params
                .add_beta("server-side-fallback-2026-07-01")
                .fallbacks(BetaFallbacksParam::Default);
        }
        let params = params.output_config(output);
        let message =
            self.claude(|client| async move { client.beta().messages().create(params).await })?;
        match message.stop_reason {
            Some(BetaStopReason::Refusal) => Err(declined()),
            Some(BetaStopReason::MaxTokens) => Err(cut_off()),
            Some(BetaStopReason::EndTurn) => Ok(message.text()),
            _ => Err(unclear()),
        }
    }

    /// Runs on a thread of its own, because the caller may already be inside an async runtime.
    fn claude<T: Send, F>(&self, work: impl FnOnce(anthropic::Client) -> F + Send) -> Result<T>
    where
        F: Future<Output = std::result::Result<T, CallError>>,
    {
        let run = || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| failed("The assistant could not start.", &error.to_string()))?;
            runtime.block_on(async {
                let client = anthropic::Client::builder()
                    .api_key(self.secret)
                    .base_url(&self.endpoints.anthropic)
                    .timeout(PATIENCE)
                    .build()
                    .map_err(|error| {
                        failed("The assistant could not start.", &error.to_string())
                    })?;
                work(client).await.map_err(|error| self.explain_claude(&error))
            })
        };
        std::thread::scope(|scope| scope.spawn(run).join())
            .unwrap_or_else(|_| Err(failed("The assistant stopped unexpectedly.", "")))
    }

    fn explain_claude(&self, error: &CallError) -> Error {
        match error {
            CallError::Api(error) => {
                let status = match error.kind() {
                    ApiErrorKind::Authentication => 401,
                    ApiErrorKind::PaymentRequired => 402,
                    ApiErrorKind::PermissionDenied => 403,
                    ApiErrorKind::NotFound => 404,
                    ApiErrorKind::ContentTooLarge => 413,
                    ApiErrorKind::RateLimit => 429,
                    ApiErrorKind::BadRequest => 400,
                    _ => 500,
                };
                self.explain(status, error.message().unwrap_or_default())
            }
            CallError::Timeout(_) => too_slow(),
            CallError::Connection(error) => self.offline(&error.to_string()),
            other => unclear().with_detail(&other.to_string()),
        }
    }

    fn ask_open_ai(&self, model: &str, request: &Request) -> Result<String> {
        let input: Vec<_> = request
            .turns
            .iter()
            .map(|turn| {
                let role = if turn.from_person { "user" } else { "assistant" };
                json!({ "role": role, "content": turn.text })
            })
            .collect();
        let answer = self.send(
            "/v1/responses",
            &json!({
                "model": model,
                "instructions": request.instructions,
                "input": input,
                "store": false,
                "max_output_tokens": MAX_TOKENS,
                "text": { "format": {
                    "type": "json_schema",
                    "name": "answer",
                    "schema": request.schema,
                    "strict": true,
                } },
            }),
        )?;
        let content = || {
            let items = answer["output"].as_array().into_iter().flatten();
            items
                .filter(|item| item["type"] == "message")
                .flat_map(|item| item["content"].as_array().into_iter().flatten())
        };
        if content().any(|part| part["type"] == "refusal")
            || answer["incomplete_details"]["reason"] == "content_filter"
        {
            return Err(declined());
        }
        match answer["status"].as_str() {
            Some("completed") => {
                Ok(content().filter_map(|part| part["text"].as_str()).collect::<String>())
            }
            Some("incomplete") => Err(cut_off()),
            _ => Err(unclear()),
        }
    }

    fn ask_gemini(&self, model: &str, request: &Request) -> Result<String> {
        let input: Vec<_> = request
            .turns
            .iter()
            .map(|turn| {
                let kind = if turn.from_person { "user_input" } else { "model_output" };
                json!({ "type": kind, "content": [{ "type": "text", "text": turn.text }] })
            })
            .collect();
        let answer = self.send(
            "/v1beta/interactions",
            &json!({
                "model": model,
                "system_instruction": request.instructions,
                "input": input,
                "store": false,
                "generation_config": { "max_output_tokens": MAX_TOKENS },
                "response_format": {
                    "type": "text",
                    "mime_type": "application/json",
                    "schema": request.schema,
                },
            }),
        )?;
        match answer["status"].as_str() {
            Some("completed") => {
                let steps = answer["steps"].as_array().into_iter().flatten();
                Ok(steps
                    .filter(|step| step["type"] == "model_output")
                    .flat_map(|step| texts(&step["content"], "text"))
                    .collect())
            }
            Some("incomplete") => Err(cut_off()),
            Some("failed") => Err(declined()),
            _ => Err(unclear()),
        }
    }

    fn ask_local(&self, model: &str, request: &Request) -> Result<String> {
        // The person was told that nothing leaves this computer.
        if !self.models()?.iter().any(|name| name == model) {
            return Err(Error::new(
                ErrorKind::NoAccess,
                "That model is not on this computer any more. Choose another under AI keys.",
            ));
        }
        let mut messages = vec![json!({ "role": "system", "content": request.instructions })];
        messages.extend(request.turns.iter().map(|turn| {
            let role = if turn.from_person { "user" } else { "assistant" };
            json!({ "role": role, "content": turn.text })
        }));
        // Ollama silently drops what doesn't fit, so ask for enough room. A token is rarely
        // shorter than three bytes.
        let length: usize = request.turns.iter().map(|turn| turn.text.len()).sum();
        let room = (request.instructions.len() + length) / 3 + LOCAL_ANSWER;
        if room > *LOCAL_ROOM.end() {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "That is too much for an AI on this computer. Ask about something smaller.",
            ));
        }
        let answer = self.send(
            "/api/chat",
            &json!({
                "model": model,
                "messages": messages,
                "stream": false,
                "format": request.schema,
                "options": {
                    "num_ctx": room.next_multiple_of(4_096).max(*LOCAL_ROOM.start()),
                    "num_predict": LOCAL_ANSWER,
                },
            }),
        )?;
        match (answer["done"].as_bool(), answer["done_reason"].as_str()) {
            (Some(true), Some("length")) => Err(cut_off()),
            (Some(true), _) => {
                answer["message"]["content"].as_str().map(Into::into).ok_or_else(unclear)
            }
            _ => Err(unclear()),
        }
    }

    fn agent(&self) -> Agent {
        let local = self.provider == Provider::Local;
        let mut config = Agent::config_builder();
        if local {
            // A proxy is another computer.
            config = config.proxy(None);
        }
        config
            .timeout_global(Some(if local { LOCAL_PATIENCE } else { PATIENCE }))
            .http_status_as_error(false)
            // A redirect could carry the key to another site.
            .max_redirects(0)
            .user_agent("Branchboard")
            .build()
            .into()
    }

    fn address(&self, path: &str) -> String {
        let site = match self.provider {
            Provider::Gemini => &self.endpoints.gemini,
            Provider::Local => &self.endpoints.local,
            _ => &self.endpoints.open_ai,
        };
        format!("{site}{path}")
    }

    fn with_key<B>(&self, request: RequestBuilder<B>) -> RequestBuilder<B> {
        match self.provider {
            Provider::Gemini => request.header("x-goog-api-key", self.secret),
            Provider::Local => request,
            _ => request.header("Authorization", format!("Bearer {}", self.secret)),
        }
    }

    fn get(&self, path: &str) -> std::result::Result<Response<Body>, ureq::Error> {
        self.with_key(self.agent().get(self.address(path))).call()
    }

    fn send(&self, path: &str, body: &Value) -> Result<Value> {
        self.read(self.with_key(self.agent().post(self.address(path))).send_json(body))
    }

    fn read(&self, answer: std::result::Result<Response<Body>, ureq::Error>) -> Result<Value> {
        let mut answer = answer.map_err(|error| match error {
            ureq::Error::Timeout(_) => too_slow(),
            error => self.offline(&error.to_string()),
        })?;
        let status = answer.status().as_u16();
        let body: Option<Value> = answer.body_mut().read_json().ok();
        if status == 200 {
            return body.ok_or_else(unclear);
        }
        let said = body.as_ref().and_then(|body| {
            // Ollama gives only the text.
            body["error"]["message"].as_str().or_else(|| body["error"].as_str())
        });
        Err(self.explain(status, said.unwrap_or_default()))
    }

    fn explain(&self, status: u16, said: &str) -> Error {
        let name = self.provider.name();
        // Providers repeat part of the key when they refuse it.
        let said = if status == 401 { "" } else { said };
        if self.provider == Provider::Local {
            return failed("The AI on this computer could not answer.", said);
        }
        let (kind, message) = match status {
            400 if self.provider == Provider::Gemini && said.contains("API key") => {
                return Error::new(
                    ErrorKind::SignedOut,
                    format!("{name} did not accept this key."),
                );
            }
            401 => (ErrorKind::SignedOut, format!("{name} did not accept this key.")),
            402 => (ErrorKind::AiFailed, format!("Your {name} account has no credit left.")),
            403 => (ErrorKind::NoAccess, format!("This key may not use that model at {name}.")),
            404 => (ErrorKind::NoAccess, format!("{name} doesn't offer that model to this key.")),
            413 => (ErrorKind::InvalidInput, "That is too much to send at once.".into()),
            429 => (
                ErrorKind::AiFailed,
                format!("{name} wants you to wait, or your account there has no credit left."),
            ),
            500.. => {
                (ErrorKind::AiFailed, format!("{name} has a problem right now. Try again later."))
            }
            _ => (ErrorKind::AiFailed, format!("{name} could not answer.")),
        };
        Error::new(kind, message).with_detail(said)
    }

    fn offline(&self, detail: &str) -> Error {
        if self.provider == Provider::Local {
            return Error::new(
                ErrorKind::AiFailed,
                "Ollama isn't running on this computer. Open it, or install it first.",
            )
            .with_detail(detail);
        }
        let message = format!("{} could not be reached. Are you online?", self.provider.name());
        Error::new(ErrorKind::Offline, message).with_detail(detail)
    }
}

fn texts<'a>(list: &'a Value, field: &'a str) -> impl Iterator<Item = &'a str> {
    list.as_array().into_iter().flatten().filter_map(move |item| item[field].as_str())
}

fn failed(message: &str, detail: &str) -> Error {
    Error::new(ErrorKind::AiFailed, message).with_detail(detail)
}

fn declined() -> Error {
    failed("The assistant declined to answer this.", "")
}

fn cut_off() -> Error {
    failed("The answer was too long. Ask about something smaller.", "")
}

pub(crate) fn unclear() -> Error {
    failed("The assistant's answer could not be understood. Try again.", "")
}

fn too_slow() -> Error {
    Error::new(ErrorKind::TimedOut, "The assistant took too long to answer. Try again.")
}
