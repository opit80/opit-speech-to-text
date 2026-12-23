use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::prompts::effective_style;
use super::response::{TranscriptFrame, editing_limit, strip_transcript_answer};
use super::{CleanupConfig, CleanupError, CleanupPrompt, catalog, fidelity, guard, strip_answer_with_limit, styles};

/// Conversation buffers deliberately do not implement Debug.
#[derive(Clone, Serialize)]
pub struct ChatMessage {
    pub role: &'static str,
    pub content: String,
}

/// Not Debug: contains a secret and may hold transcript request buffers.
pub struct CleanupClient {
    client: reqwest::Client,
    config: CleanupConfig,
    key: Option<String>,
    loopback_http: bool,
    /// Ask for no thinking although the user set no effort; cleared when the service refuses it.
    skip_thinking: AtomicBool,
}

/// Per-operation metadata; never contains request or response material.
#[derive(Default)]
pub struct CleanupStats {
    attempts: AtomicU32,
    response_headers_ms: AtomicU64,
    max_tokens: AtomicU32,
    guard_rejection: AtomicU8,
}

impl CleanupStats {
    pub fn attempts(&self) -> u32 {
        self.attempts.load(Ordering::Relaxed)
    }

    pub fn response_headers_ms(&self) -> Option<u64> {
        self.response_headers_ms.load(Ordering::Relaxed).checked_sub(1)
    }

    pub fn max_tokens(&self) -> u32 {
        self.max_tokens.load(Ordering::Relaxed)
    }

    pub fn guard_rejection(&self) -> &'static str {
        match self.guard_rejection.load(Ordering::Relaxed) {
            value if value == guard::Rejection::Framing as u8 => "framing_or_length",
            value if value == guard::Rejection::MetaReply as u8 => "meta_reply",
            value if value == guard::Rejection::Answered as u8 => "answered",
            _ => "none",
        }
    }

    fn reject(&self, reason: guard::Rejection) -> CleanupError {
        self.guard_rejection.store(reason as u8, Ordering::Relaxed);
        CleanupError::BadResponse
    }
}

fn network_error(error: reqwest::Error) -> CleanupError {
    if error.is_timeout() { CleanupError::Timeout } else { CleanupError::Network }
}

fn status_error(status: u16) -> CleanupError {
    match status {
        401 | 403 => CleanupError::InvalidKey,
        402 => CleanupError::PaymentRequired,
        404 => CleanupError::ModelNotFound,
        429 => CleanupError::RateLimited,
        500..=599 => CleanupError::Server,
        _ => CleanupError::Rejected,
    }
}

impl CleanupClient {
    pub fn new(config: CleanupConfig, key: Option<String>) -> Result<Self, CleanupError> {
        let config = config.for_style(&effective_style(&config));
        let url = reqwest::Url::parse(config.base_url.trim()).map_err(|_| CleanupError::Rejected)?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || config.model.trim().is_empty()
            // An address from the catalogue that still has a part to fill in.
            || config.base_url.contains('{')
        {
            return Err(CleanupError::Rejected);
        }
        let loopback_http = url.scheme() == "http";
        if loopback_http {
            let loopback = match url.host() {
                Some(url::Host::Domain(host)) => host == "localhost",
                Some(url::Host::Ipv4(address)) => address.is_loopback(),
                Some(url::Host::Ipv6(address)) => address.is_loopback(),
                None => false,
            };
            if !loopback {
                return Err(CleanupError::InsecureEndpoint);
            }
        }
        let key = key.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if config.api_key_ref.is_some() && key.is_none() {
            return Err(CleanupError::MissingKey);
        }
        let client = Self::http_client(loopback_http)?;
        let skip_thinking = AtomicBool::new(catalog::can_skip_thinking(&config.base_url, &config.model));
        Ok(Self { client, config, key, loopback_http, skip_thinking })
    }

    fn http_client(loopback_http: bool) -> Result<reqwest::Client, CleanupError> {
        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(3))
            .pool_idle_timeout(Duration::from_secs(10));
        if loopback_http {
            use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
            // Cleartext requests must stay on this machine, including with a system proxy.
            let addresses = [SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), SocketAddr::from((Ipv6Addr::LOCALHOST, 0))];
            builder = builder.no_proxy().resolve_to_addrs("localhost", &addresses);
        }
        builder.build().map_err(network_error)
    }

    fn request(&self, suffix: &str) -> reqwest::RequestBuilder {
        self.request_with(&self.client, suffix)
    }

    fn request_with(&self, client: &reqwest::Client, suffix: &str) -> reqwest::RequestBuilder {
        let url = format!("{}/{}", self.config.base_url.trim().trim_end_matches('/'), suffix);
        let request = if suffix == "models" { client.get(url) } else { client.post(url) };
        match &self.key {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }

    pub async fn warm_up(&self) {
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            if let Ok(response) = self.request("models").send().await {
                let _ = response.bytes().await;
            }
        })
        .await;
    }

    pub async fn clean(&self, text: &str, system: &CleanupPrompt) -> Result<String, CleanupError> {
        self.clean_with_stats(text, system, &CleanupStats::default()).await
    }

    pub(super) fn output_budget(&self, input_len: usize) -> usize {
        let base = if self.allows_expansion() {
            // A token per allowed character also leaves room for non-English output and for thinking.
            self.output_limit(input_len)
        } else {
            input_len.saturating_mul(2).saturating_add(128)
        };
        let reasons = self.reasoning_effort().is_some() || (!self.allows_expansion() && self.may_reason());
        with_headroom(base, reasons)
    }

    fn may_reason(&self) -> bool {
        self.reasoning_effort().is_some() || catalog::may_reason(&self.config.base_url, &self.config.model)
    }

    fn custom_instructions(&self) -> bool {
        let style = self.config.active_style();
        !styles::BUILTIN_IDS.contains(&style.id.as_str()) || !style.prompt.trim().is_empty()
    }

    fn allows_expansion(&self) -> bool {
        self.config.active_style_id == "prompt" || self.custom_instructions()
    }

    pub(super) fn output_limit(&self, input_chars: usize) -> usize {
        if self.allows_expansion() {
            input_chars.saturating_mul(6).saturating_add(1024).clamp(8192, 32768)
        } else {
            editing_limit(input_chars)
        }
    }

    fn reasoning_effort(&self) -> Option<&str> {
        self.config.reasoning_effort.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }

    /// Thinking makes models reword more, which is the opposite of what Clean is for.
    fn skips_thinking(&self) -> bool {
        self.config.active_style_id == "clean"
            && !self.custom_instructions()
            && self.reasoning_effort().is_none()
            && self.skip_thinking.load(Ordering::Relaxed)
    }

    pub async fn clean_with_stats(
        &self,
        text: &str,
        system: &CleanupPrompt,
        stats: &CleanupStats,
    ) -> Result<String, CleanupError> {
        let frame = TranscriptFrame::for_input(text);
        let user = format!("{}\n{text}\n{}", frame.opening, frame.closing);
        // Budget by UTF-8 bytes to retain extra headroom for Turkish and other non-ASCII text.
        let system_text = system.framed(&frame);
        let budget = self.output_budget(text.len());
        let answer = if self.skips_thinking() {
            match self.edit(&user, &system_text, budget, Some("none"), stats).await {
                // A refused request produced nothing, so asking again without the setting is safe.
                Err(CleanupError::Rejected) => {
                    let answer = self.edit(&user, &system_text, budget, None, stats).await?;
                    self.skip_thinking.store(false, Ordering::Relaxed);
                    answer
                }
                result => result?,
            }
        } else {
            self.edit(&user, &system_text, budget, self.reasoning_effort(), stats).await?
        };
        let answer = strip_transcript_answer(&answer, text, self.output_limit(text.chars().count()), &frame)
            .map_err(|_| stats.reject(guard::Rejection::Framing))?;
        if !self.custom_instructions() {
            let prompt_style = self.config.active_style_id == "prompt";
            guard::check(text, &answer, prompt_style).map_err(|reason| stats.reject(reason))?;
            // Clean only repairs recognition; the other styles are meant to reword.
            if self.config.active_style_id == "clean" {
                return Ok(fidelity::restore(text, &answer, system.language()));
            }
        }
        Ok(answer)
    }

    /// File jobs retain their marker-aware prompt, bare input and editing-only limits.
    pub(crate) async fn clean_subtitles(&self, text: &str, system: &str) -> Result<String, CleanupError> {
        let max_tokens = with_headroom(text.len().saturating_mul(2).saturating_add(128).max(2048), self.may_reason());
        let answer = self.edit(text, system, max_tokens, self.reasoning_effort(), &CleanupStats::default()).await?;
        strip_answer_with_limit(&answer, editing_limit(text.chars().count()))
    }

    async fn edit(
        &self,
        text: &str,
        system: &str,
        max_tokens: usize,
        effort: Option<&str>,
        stats: &CleanupStats,
    ) -> Result<String, CleanupError> {
        let mut body = serde_json::json!({
            "model": self.config.model, "temperature": 0,
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": text}],
        });
        if let Some(effort) = effort {
            body["reasoning_effort"] = effort.into();
        }
        self.send_chat(body, max_tokens, stats).await
    }

    /// Shared transport for Ask conversations. Answers are not edited or shortened.
    pub async fn complete(&self, messages: &[ChatMessage]) -> Result<String, CleanupError> {
        self.send_chat(
            serde_json::json!({
                "model": self.config.model, "temperature": 0, "messages": messages,
            }),
            4096,
            &CleanupStats::default(),
        )
        .await
    }

    /// Voice modes share connection, timeout and reasoning settings, without cleanup's length ratio.
    pub async fn complete_mode(&self, messages: &[ChatMessage]) -> Result<String, CleanupError> {
        self.complete_mode_with_stats(messages, &CleanupStats::default()).await
    }

    pub async fn complete_mode_with_stats(
        &self,
        messages: &[ChatMessage],
        stats: &CleanupStats,
    ) -> Result<String, CleanupError> {
        // Keep voice generation's larger existing allowance, including reasoning headroom.
        let mut body = serde_json::json!({
            "model": self.config.model, "temperature": 0, "messages": messages,
        });
        if let Some(effort) = self.reasoning_effort() {
            body["reasoning_effort"] = effort.into();
        }
        self.send_chat(body, 16384, stats).await
    }

    async fn send_chat(
        &self,
        mut body: serde_json::Value,
        max_tokens: usize,
        stats: &CleanupStats,
    ) -> Result<String, CleanupError> {
        let started = tokio::time::Instant::now();
        let deadline = started + Duration::from_secs(u64::from(self.config.timeout_seconds.clamp(1, 3600)));
        adapt_body(&mut body, &self.config.base_url, &self.config.model, max_tokens);
        stats.max_tokens.store(max_tokens as u32, Ordering::Relaxed);

        let send = |client| self.request_with(client, "chat/completions").json(&body).send();
        stats.attempts.fetch_add(1, Ordering::Relaxed);
        let mut response = match tokio::time::timeout_at(deadline, send(&self.client)).await {
            Ok(Err(error)) if error.is_connect() && tokio::time::Instant::now() < deadline => {
                // Only connection setup is safe to retry. Once a POST may have been sent,
                // a disconnect or a slow response cannot justify another generation.
                let fresh = Self::http_client(self.loopback_http).map_err(|_| network_error(error))?;
                stats.attempts.fetch_add(1, Ordering::Relaxed);
                tokio::time::timeout_at(deadline, send(&fresh)).await
            }
            result => result,
        }
        .map_err(|_| CleanupError::Timeout)?
        .map_err(network_error)?;
        stats.response_headers_ms.store(started.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);

        match response.status().as_u16() {
            200..=299 => {}
            400 => return Err(inspect_rejection(response, deadline).await),
            status => return Err(status_error(status)),
        }
        #[derive(Deserialize)]
        struct Reply {
            choices: Vec<Choice>,
        }
        #[derive(Deserialize)]
        struct Choice {
            message: Message,
            finish_reason: Option<String>,
        }
        #[derive(Deserialize)]
        struct Message {
            content: Option<String>,
        }
        // Never include JSON errors: they can quote transcript or server text.
        let mut bytes = Vec::new();
        while let Some(chunk) = tokio::time::timeout_at(deadline, response.chunk())
            .await
            .map_err(|_| CleanupError::Timeout)?
            .map_err(network_error)?
        {
            if bytes.len().saturating_add(chunk.len()) > 512 * 1024 {
                return Err(CleanupError::BadResponse);
            }
            bytes.extend_from_slice(&chunk);
        }
        let reply: Reply = serde_json::from_slice(&bytes).map_err(|_| CleanupError::BadResponse)?;
        let choice = reply.choices.first().ok_or(CleanupError::BadResponse)?;
        if choice.finish_reason.as_deref() == Some("length") {
            return Err(CleanupError::Truncated);
        }
        if choice.finish_reason.as_deref().is_some_and(|s| s != "stop") {
            return Err(CleanupError::BadResponse);
        }
        let answer = choice.message.content.as_deref().unwrap_or_default().trim();
        if answer.is_empty() {
            return Err(CleanupError::BadResponse);
        }
        Ok(answer.into())
    }
}

/// Thinking counts against the same limit as the answer.
fn with_headroom(base: usize, reasons: bool) -> usize {
    base.saturating_add(if reasons { 4096 } else { 0 }).min(16384)
}

/// Reasoning models reject a chosen temperature, and OpenAI also renamed their token limit.
fn adapt_body(body: &mut serde_json::Value, base_url: &str, model: &str, max_tokens: usize) {
    let mut limit = "max_tokens";
    if catalog::fixed_temperature(base_url, model) {
        if let Some(body) = body.as_object_mut() {
            body.remove("temperature");
        }
        if base_url.trim().starts_with("https://api.openai.com/") {
            limit = "max_completion_tokens";
        }
    }
    body[limit] = max_tokens.into();
}

async fn inspect_rejection(mut response: reqwest::Response, request_deadline: tokio::time::Instant) -> CleanupError {
    const LIMIT: usize = 64 * 1024;
    let deadline = request_deadline.min(tokio::time::Instant::now() + Duration::from_millis(500));
    let mut prefix = Vec::new();
    while prefix.len() < LIMIT {
        let Ok(Ok(Some(chunk))) = tokio::time::timeout_at(deadline, response.chunk()).await else {
            break;
        };
        let take = chunk.len().min(LIMIT - prefix.len());
        prefix.extend_from_slice(&chunk[..take]);
    }
    if let Ok(body) = serde_json::from_slice::<serde_json::Value>(&prefix) {
        let error = &body["error"];
        let invalid_key = |field: &serde_json::Value| field.as_str() == Some("API_KEY_INVALID");
        let invalid_fields =
            |value: &serde_json::Value| ["code", "reason"].iter().any(|field| invalid_key(&value[*field]));
        if invalid_fields(&body)
            || invalid_fields(error)
            || invalid_key(&error["status"])
            || error["details"].as_array().is_some_and(|details| details.iter().any(invalid_fields))
        {
            return CleanupError::InvalidKey;
        }
    }
    CleanupError::Rejected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::RuleSet;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    /// The efforts sent by two dictations to a service that may refuse the setting.
    async fn efforts_sent(style: &str, set: Option<&str>, refuses: bool) -> Vec<Option<String>> {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(move |request: &Request| {
                let body: serde_json::Value = request.body_json().unwrap();
                if refuses && body.get("reasoning_effort").is_some() {
                    return ResponseTemplate::new(400);
                }
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"choices": [{"message": {"content": "Atlas ayarlarını aç."}}]}))
            })
            .mount(&server)
            .await;
        let config = CleanupConfig {
            base_url: server.uri(),
            api_key_ref: None,
            active_style_id: style.into(),
            reasoning_effort: set.map(Into::into),
            ..Default::default()
        };
        let system = crate::cleanup::system_prompt(&config, "tr", &RuleSet::empty(), "");
        let client = CleanupClient::new(config, None).unwrap();
        assert!(!client.skip_thinking.load(Ordering::Relaxed), "unknown servers get no extra setting");
        client.skip_thinking.store(true, Ordering::Relaxed);
        for _ in 0..2 {
            assert_eq!(client.clean("atlas ayarlarını aç", &system).await.unwrap(), "Atlas ayarlarını aç.");
        }
        let sent = server.received_requests().await.unwrap();
        sent.iter()
            .map(|r| r.body_json::<serde_json::Value>().unwrap()["reasoning_effort"].as_str().map(Into::into))
            .collect()
    }

    #[tokio::test]
    async fn clean_asks_for_no_thinking_unless_an_effort_is_set() {
        let none = || Some("none".to_string());
        assert_eq!(efforts_sent("clean", None, false).await, [none(), none()]);
        assert_eq!(efforts_sent("clean", Some("low"), false).await, [Some("low".into()), Some("low".into())]);
        assert_eq!(efforts_sent("formal", None, false).await, [None, None]);
    }

    #[tokio::test]
    async fn a_service_that_refuses_the_setting_is_asked_without_it_from_then_on() {
        assert_eq!(efforts_sent("clean", None, true).await, [Some("none".into()), None, None]);
    }

    #[test]
    fn thinking_gets_its_own_tokens_even_without_an_effort_setting() {
        let budget = |base_url: &str, model: &str, effort: Option<&str>| {
            let config = CleanupConfig {
                base_url: base_url.into(),
                model: model.into(),
                api_key_ref: None,
                reasoning_effort: effort.map(Into::into),
                ..Default::default()
            };
            CleanupClient::new(config, None).unwrap().output_budget(213)
        };
        let fireworks = "https://api.fireworks.ai/inference/v1";
        let deepseek = "accounts/fireworks/routers/deepseek-v4p1-flash-1017-ultrafast";
        assert_eq!(budget(fireworks, deepseek, None), 554 + 4096);
        assert_eq!(budget(fireworks, deepseek, Some("low")), 554 + 4096);
        assert_eq!(budget("https://api.openai.com/v1", "gpt-4.1-mini", None), 554);
        assert_eq!(budget("http://127.0.0.1:11434/v1", "any", None), 554);
        assert_eq!(budget("http://127.0.0.1:11434/v1", "any", Some("low")), 554 + 4096);
    }

    #[test]
    fn requests_fit_reasoning_models_without_changing_the_others() {
        let body = |url: &str, model: &str| {
            let mut body = serde_json::json!({"model": model, "temperature": 0});
            adapt_body(&mut body, url, model, 64);
            body
        };
        let openai = "https://api.openai.com/v1";
        assert_eq!(
            body(openai, "gpt-4.1-mini"),
            serde_json::json!({"model":"gpt-4.1-mini","temperature":0,"max_tokens":64})
        );
        assert_eq!(body(openai, "gpt-5-mini"), serde_json::json!({"model":"gpt-5-mini","max_completion_tokens":64}));
        assert_eq!(body("https://my.example/v1", "gpt-5-mini")["temperature"], 0);
    }

    #[test]
    fn an_address_with_an_unfilled_part_is_never_contacted() {
        let config = CleanupConfig {
            base_url: "https://api.cloudflare.com/client/v4/accounts/{CLOUDFLARE_ACCOUNT_ID}/ai/v1".into(),
            ..CleanupConfig::default()
        };
        assert_eq!(CleanupClient::new(config, Some("key".into())).err(), Some(CleanupError::Rejected));
    }

    #[test]
    fn cleanup_404_reports_an_unavailable_model() {
        assert_eq!(status_error(404), CleanupError::ModelNotFound);
        assert_eq!(
            status_error(404).to_string(),
            "cleanup model was not found or is unavailable; choose another model"
        );
    }
}
