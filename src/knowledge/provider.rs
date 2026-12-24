//! One request to a model, whichever provider serves it: instructions and a document in, one
//! JSON object out.

use std::time::Duration;

use anthropic::types::messages::{
    JsonOutputFormat, MessageCreateParams, MessageParam, OutputConfig, StopReason,
};
use anthropic::CallError;
use reqwest::StatusCode;
use serde_json::{json, Value};

use crate::models::knowledge::{AiProvider, AiProviderKind};
use crate::utils::outbound;

/// Longest one model call may take. An analysis makes at most four (two questions, each asked
/// again once), which fit in `db::ai::CLAIM_EXPIRY_MINUTES`.
const CALL_TIMEOUT: Duration = Duration::from_secs(8 * 60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Most tokens an answer may take, reasoning included.
const MAX_OUTPUT_TOKENS: i64 = 16_000;

/// What a model is asked to do.
pub struct Prompt {
    pub system: String,
    pub user: String,
    /// JSON schema of the answer.
    pub schema: Value,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The provider cannot be reached or takes no more requests for now: nothing is wrong with
    /// the document.
    #[error("{why}")]
    Unavailable {
        why: String,
        /// How long the provider asks to be left alone.
        retry_after: Option<Duration>,
    },
    /// The provider gave up on this request, or took too long: the provider or the document.
    #[error("{0}")]
    Broke(String),
    /// The provider refused the request, so asking again changes nothing.
    #[error("{0}")]
    Rejected(String),
    /// The model answered with something unusable; another try may do better.
    #[error("{0}")]
    BadAnswer(String),
}

impl ProviderError {
    fn unavailable(why: String) -> Self {
        Self::Unavailable {
            why,
            retry_after: None,
        }
    }
}

impl AiProvider {
    fn base_url(&self, kind: AiProviderKind) -> String {
        self.base_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or(kind.default_base_url())
            .trim_end_matches('/')
            .to_string()
    }
}

/// Asks `provider` and returns the JSON object it answered with.
pub async fn ask(provider: &AiProvider, prompt: &Prompt) -> Result<Value, ProviderError> {
    let kind = AiProviderKind::parse(&provider.kind).ok_or_else(|| {
        ProviderError::Rejected(format!("unknown provider kind {}", provider.kind))
    })?;
    let base_url = provider.base_url(kind);
    let answer = match kind {
        AiProviderKind::Ollama => ollama(provider, &base_url, prompt).await?,
        AiProviderKind::OpenaiCompatible => openai(provider, &base_url, prompt).await?,
        AiProviderKind::Anthropic => claude(provider, base_url, prompt).await?,
    };
    json_object(&answer)
}

/// The JSON object in `answer`, which may be wrapped in prose or a code fence, or follow the
/// model's thoughts, when the model was not held to the schema.
fn json_object(answer: &str) -> Result<Value, ProviderError> {
    const THOUGHTS_END: &str = "</think>";
    let answer = answer
        .rsplit_once(THOUGHTS_END)
        .map_or(answer, |(_, answer)| answer);
    let first_object = |(start, _)| {
        let mut values = serde_json::Deserializer::from_str(&answer[start..]).into_iter::<Value>();
        values.next()?.ok()
    };
    answer
        .match_indices('{')
        .find_map(first_object)
        .ok_or_else(|| ProviderError::BadAnswer("the model did not answer with JSON".into()))
}

fn http_client() -> Result<reqwest::Client, ProviderError> {
    outbound::client_builder()
        .timeout(CALL_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .build()
        .map_err(|e| ProviderError::unavailable(format!("HTTP client: {e}")))
}

/// Tokens of context Ollama must reserve: the prompt at a pessimistic two characters a token
/// (Vietnamese runs denser than English), plus the answer. Ollama silently drops the start of a
/// prompt that does not fit its default window.
fn ollama_context(prompt: &Prompt) -> usize {
    let chars = prompt.system.chars().count() + prompt.user.chars().count();
    (chars / 2 + 2048).next_multiple_of(1024)
}

async fn ollama(p: &AiProvider, base_url: &str, prompt: &Prompt) -> Result<String, ProviderError> {
    let body = json!({
        "model": p.model,
        "stream": false,
        "think": false,
        "format": prompt.schema,
        "options": { "temperature": 0, "num_ctx": ollama_context(prompt) },
        "messages": messages(prompt),
    });
    let answer = post(p, &format!("{base_url}/api/chat"), &body).await?;
    text_at(&answer, "/message/content")
}

async fn openai(p: &AiProvider, base_url: &str, prompt: &Prompt) -> Result<String, ProviderError> {
    let url = format!("{base_url}/chat/completions");
    let mut body = json!({
        "model": p.model,
        "messages": messages(prompt),
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "document", "strict": true, "schema": prompt.schema },
        },
    });
    let answer = match post(p, &url, &body).await {
        // Not every compatible server knows json_schema; the prompt describes the object too.
        Err(ProviderError::Rejected(why)) if why.starts_with("HTTP 400") => {
            tracing::debug!(
                "{} refused structured output, asking without it: {why}",
                p.name
            );
            body.as_object_mut().map(|b| b.remove("response_format"));
            post(p, &url, &body).await?
        }
        other => other?,
    };
    text_at(&answer, "/choices/0/message/content")
}

fn messages(prompt: &Prompt) -> Value {
    json!([
        { "role": "system", "content": prompt.system },
        { "role": "user", "content": prompt.user },
    ])
}

fn text_at(answer: &Value, pointer: &str) -> Result<String, ProviderError> {
    answer
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| ProviderError::BadAnswer("the provider's reply holds no text".into()))
}

async fn post(p: &AiProvider, url: &str, body: &Value) -> Result<Value, ProviderError> {
    let mut request = http_client()?.post(url).json(body);
    if let Some(key) = p.api_key.as_deref().filter(|k| !k.is_empty()) {
        request = request.bearer_auth(key);
    }
    let response = request.send().await.map_err(request_error)?;
    let status = response.status();
    let seconds = response.headers().get(reqwest::header::RETRY_AFTER);
    let retry_after = seconds
        .and_then(|v| v.to_str().ok()?.trim().parse().ok())
        .map(Duration::from_secs);
    let text = response
        .text()
        .await
        .map_err(|e| ProviderError::Broke(format!("reply cut off: {}", e.without_url())))?;
    if !status.is_success() {
        return Err(status_error(status, &text, retry_after));
    }
    serde_json::from_str(&text)
        .map_err(|_| ProviderError::BadAnswer("the provider's reply is not JSON".into()))
}

fn request_error(e: reqwest::Error) -> ProviderError {
    let slow = e.is_timeout() && !e.is_connect();
    // `without_url`: a base URL may carry credentials.
    let e = e.without_url();
    if slow {
        ProviderError::Broke(format!("the provider took too long: {e}"))
    } else {
        ProviderError::unavailable(format!("cannot reach the provider: {e}"))
    }
}

fn status_error(status: StatusCode, body: &str, retry_after: Option<Duration>) -> ProviderError {
    /// "Overloaded", which Claude answers with.
    const OVERLOADED: u16 = 529;
    let detail: String = body.chars().take(300).collect();
    let why = format!("HTTP {}: {}", status.as_u16(), detail.trim());
    match status {
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
            ProviderError::Unavailable { why, retry_after }
        }
        status if status.as_u16() == OVERLOADED => ProviderError::Unavailable { why, retry_after },
        StatusCode::REQUEST_TIMEOUT => ProviderError::Broke(why),
        status if status.is_server_error() => ProviderError::Broke(why),
        _ => ProviderError::Rejected(why),
    }
}

async fn claude(
    p: &AiProvider,
    base_url: String,
    prompt: &Prompt,
) -> Result<String, ProviderError> {
    let Some(key) = p.api_key.clone().filter(|k| !k.is_empty()) else {
        return Err(ProviderError::Rejected(
            "the provider has no API key".into(),
        ));
    };
    // The SDK brings its own HTTP client, without the address check of `outbound`.
    outbound::validate_outbound_url(&base_url)
        .await
        .map_err(|e| ProviderError::unavailable(format!("provider address: {e}")))?;
    let client = anthropic::ClientBuilder::new()
        .api_key(key)
        .base_url(base_url)
        .connect_timeout(CONNECT_TIMEOUT)
        .total_timeout(CALL_TIMEOUT)
        .build()
        .map_err(|e| ProviderError::Rejected(format!("Claude client: {e}")))?;
    let params = MessageCreateParams::new(
        p.model.clone(),
        [MessageParam::user(prompt.user.clone())],
        MAX_OUTPUT_TOKENS,
    )
    .system(prompt.system.clone())
    .output_config(OutputConfig::new().format(JsonOutputFormat::new(prompt.schema.clone())));
    let message = client
        .messages()
        .create(params)
        .await
        .map_err(claude_error)?;
    match message.stop_reason {
        Some(StopReason::Refusal) => Err(ProviderError::Rejected(
            "the model declined to read this document".into(),
        )),
        Some(StopReason::MaxTokens | StopReason::SchemaEnforcementFailed) => Err(
            ProviderError::BadAnswer("the model did not finish a valid answer".into()),
        ),
        _ => Ok(message.text().to_string()),
    }
}

fn claude_error(error: CallError) -> ProviderError {
    match error {
        CallError::Api(e) => match StatusCode::from_u16(u16::from(e.status())) {
            Ok(status) => status_error(status, &e.to_string(), e.retry_after()),
            Err(_) => ProviderError::Broke(e.to_string()),
        },
        CallError::Timeout(e) => ProviderError::Broke(format!("the provider took too long: {e}")),
        other => ProviderError::unavailable(format!("cannot reach the provider: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_found_inside_fences_and_prose() {
        let fenced = "Here you go:\n```json\n{\"title\": \"a {b}\"}\n```";
        assert_eq!(json_object(fenced).unwrap()["title"], "a {b}");
        for bad in ["", "no json", "} {", "[1]", "{\"cut\": "] {
            assert!(
                matches!(json_object(bad), Err(ProviderError::BadAnswer(_))),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn json_is_found_after_the_models_thoughts() {
        let thought = "<think>Maybe {\"title\": \"draft\"} or {x}?</think>\n{\"title\": \"b\"}";
        assert_eq!(json_object(thought).unwrap()["title"], "b");
        let prose = "The set {a, b} is described by {\"title\": \"c\"} {end}";
        assert_eq!(json_object(prose).unwrap()["title"], "c");
    }

    #[test]
    fn overload_is_waited_out_and_failure_counted() {
        let error = |code| {
            let status = StatusCode::from_u16(code).unwrap();
            status_error(status, "", Some(Duration::from_secs(7)))
        };
        for code in [429, 503, 529] {
            let waits = matches!(error(code), ProviderError::Unavailable { retry_after: Some(d), .. }
                if d.as_secs() == 7);
            assert!(waits, "{code}");
        }
        for code in [408, 500, 502, 504] {
            assert!(matches!(error(code), ProviderError::Broke(_)), "{code}");
        }
        for code in [400, 401, 403, 404] {
            assert!(matches!(error(code), ProviderError::Rejected(_)), "{code}");
        }
    }

    #[test]
    fn ollama_gets_room_for_the_whole_prompt() {
        let prompt = Prompt {
            system: "s".repeat(2000),
            user: "ế".repeat(12_000),
            schema: json!({}),
        };
        assert!(ollama_context(&prompt) >= 9048);
    }
}
