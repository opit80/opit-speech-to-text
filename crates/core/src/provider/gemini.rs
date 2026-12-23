//! Native Gemini Transcribe adapter (Interactions API). Provider response bodies never enter errors.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::json;

use super::deepgram::{send_error, status};
use super::openai::{BASE_REQUEST_TIMEOUT, CONNECT_TIMEOUT, request_timeout};
use super::{Profile, ProviderError, RawTranscript, TranscribeRequest, Transcriber};

/// Documented limit of `custom_vocabulary`.
const MAX_TERMS: usize = 1000;

pub struct Gemini {
    client: reqwest::Client,
    profile: Profile,
    key: Option<String>,
}

impl Gemini {
    pub fn new(profile: Profile, key: Option<String>) -> Result<Self, ProviderError> {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            // Custom API-key headers and uploaded audio must never follow a redirect.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ProviderError::Network("HTTP client unavailable".into()))?;
        Ok(Self { client, profile, key: key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()) })
    }

    fn url(&self, segments: &[&str]) -> Result<url::Url, ProviderError> {
        let invalid = || ProviderError::Network("invalid provider URL".into());
        let mut url = url::Url::parse(self.profile.base_url.trim()).map_err(|_| invalid())?;
        url.path_segments_mut().map_err(|()| invalid())?.pop_if_empty().extend(segments);
        Ok(url)
    }

    fn authenticate(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.key {
            Some(key) => request.header("x-goog-api-key", key),
            None => request,
        }
    }

    /// Reads the model's description: checks the key and the model name without uploading audio.
    pub async fn test_connection(&self) -> Result<(), ProviderError> {
        let response = self
            .authenticate(self.client.get(self.url(&["models", self.profile.model.trim()])?))
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(send_error)?;
        success(response).await.map(drop)
    }

    /// Best-effort pool warm-up, without transcribing.
    pub async fn warm_up(&self) {
        let _ = self.test_connection().await;
    }

    fn body(&self, request: &TranscribeRequest<'_>) -> serde_json::Value {
        let mut transcription = json!({});
        let language = self.profile.language.trim();
        if !language.is_empty() && language != "auto" {
            transcription["language_codes"] = json!([language]);
        }
        if self.profile.send_keywords && !request.keywords.is_empty() {
            let terms: Vec<_> = request.keywords.iter().take(MAX_TERMS).collect();
            transcription["custom_vocabulary"] = json!(terms);
        }
        json!({
            "model": self.profile.model.trim(),
            "input": [{
                "type": "audio",
                "data": STANDARD.encode(&request.audio.bytes),
                "mime_type": request.audio.mime(),
            }],
            "generation_config": { "transcription_config": transcription },
            // Interactions are kept on the server by default; dictations must not be.
            "store": false,
        })
    }
}

/// Google reports a wrong API key as HTTP 400, so the reason in the body decides.
async fn success(response: reqwest::Response) -> Result<reqwest::Response, ProviderError> {
    let code = response.status().as_u16();
    let result = status(code, response.headers());
    match result {
        Ok(()) => Ok(response),
        Err(ProviderError::Http { status: 400, .. })
            if response.text().await.is_ok_and(|body| body.contains("API_KEY_INVALID")) =>
        {
            Err(ProviderError::Unauthorized(code))
        }
        Err(error) => Err(error),
    }
}

fn parse_body(body: &str) -> Result<RawTranscript, ProviderError> {
    #[derive(Deserialize)]
    struct Interaction {
        status: String,
        /// Missing when the audio contains no speech.
        #[serde(default)]
        steps: Vec<Step>,
    }
    #[derive(Deserialize)]
    struct Step {
        #[serde(default)]
        content: Vec<Content>,
    }
    #[derive(Deserialize)]
    struct Content {
        #[serde(default)]
        text: String,
    }
    let interaction: Interaction = serde_json::from_str(body)
        .map_err(|_| ProviderError::BadResponse("invalid Gemini transcription response".into()))?;
    if interaction.status != "completed" {
        return Err(ProviderError::BadResponse("the Gemini transcription did not complete".into()));
    }
    let parts: Vec<_> = interaction
        .steps
        .iter()
        .flat_map(|step| &step.content)
        .map(|content| content.text.trim())
        .filter(|text| !text.is_empty())
        .collect();
    Ok(RawTranscript { text: parts.join(" "), language: None, dropped_segments: 0, segments: Vec::new() })
}

impl Transcriber for Gemini {
    fn profile(&self) -> &Profile {
        &self.profile
    }

    async fn transcribe(&self, request: &TranscribeRequest<'_>) -> Result<RawTranscript, ProviderError> {
        let response = self
            .authenticate(self.client.post(self.url(&["interactions"])?))
            .timeout(request_timeout(BASE_REQUEST_TIMEOUT, request.audio_ms))
            .json(&self.body(request))
            .send()
            .await
            .map_err(send_error)?;
        parse_body(&success(response).await?.text().await.map_err(send_error)?)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::audio::encode::{AudioFormat, encode};
    use crate::provider::{ProviderClient, presets};

    fn profile(server: &MockServer) -> Profile {
        let mut profile = presets::gemini();
        profile.base_url = format!("{}/v1beta/", server.uri());
        profile
    }

    fn reply(text: &str) -> Value {
        json!({"status":"completed","object":"interaction","steps":[{"type":"model_output","content":[{"type":"text","text":text}]}]})
    }

    async fn sent_body(profile: Profile, server: &MockServer, terms: &[String]) -> Value {
        let audio = encode(&[0.1; 16_000], AudioFormat::Wav).unwrap();
        let client = ProviderClient::new(profile, Some(" synthetic-key\r\n".into())).unwrap();
        let raw = client
            .transcribe(&TranscribeRequest {
                audio: &audio,
                audio_ms: 1000,
                prompt: Some("private context"),
                keywords: terms,
            })
            .await
            .unwrap();
        assert_eq!(raw.text, "Merhaba dünya");
        let body: Value = server.received_requests().await.unwrap().last().unwrap().body_json().unwrap();
        assert_eq!(STANDARD.decode(body["input"][0]["data"].as_str().unwrap()).unwrap(), audio.bytes);
        body
    }

    #[tokio::test]
    async fn sends_inline_audio_language_and_terms_without_server_side_storage() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1beta/interactions"))
            .and(header("x-goog-api-key", "synthetic-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply(" Merhaba dünya ")))
            .expect(3)
            .mount(&server)
            .await;
        let terms = ["Claude Code".to_string(), "Docker".into()];
        let body = sent_body(profile(&server), &server, &terms).await;
        assert_eq!(body["model"], "gemini-transcribe-1");
        assert_eq!(body["store"], false);
        assert_eq!(body["input"][0]["type"], "audio");
        assert_eq!(body["input"][0]["mime_type"], "audio/wav");
        let config = &body["generation_config"]["transcription_config"];
        assert_eq!(config, &json!({"language_codes":["tr"],"custom_vocabulary":["Claude Code","Docker"]}));
        assert!(!body.to_string().contains("private context"));

        let mut quiet = profile(&server);
        quiet.send_keywords = false;
        quiet.language = "auto".into();
        let body = sent_body(quiet, &server, &terms).await;
        assert_eq!(body["generation_config"]["transcription_config"], json!({}));

        let many: Vec<String> = (0..1005).map(|n| format!("term{n}")).collect();
        let body = sent_body(profile(&server), &server, &many).await;
        let sent = &body["generation_config"]["transcription_config"]["custom_vocabulary"];
        assert_eq!(sent.as_array().unwrap().len(), 1000);
    }

    #[test]
    fn silence_is_an_empty_transcript_and_unfinished_or_malformed_replies_fail_safely() {
        assert_eq!(parse_body(r#"{"status":"completed","object":"interaction"}"#).unwrap().text, "");
        for body in [
            r#"{"status":"failed","steps":[{"content":[{"text":"secret"}]}]}"#,
            r#"{"steps":[{"content":[{"text":"secret"}]}]}"#,
            r#"{"status":"completed","steps":"secret"}"#,
            "secret",
        ] {
            let error = parse_body(body).unwrap_err();
            assert!(matches!(error, ProviderError::BadResponse(_)));
            assert!(!error.to_string().contains("secret"));
        }
    }

    #[tokio::test]
    async fn connection_check_reads_the_model_and_errors_never_expose_the_body() {
        let invalid_key = r#"{"error":{"code":400,"message":"secret","details":[{"reason":"API_KEY_INVALID"}]}}"#;
        for (code, body, expected) in [
            (200, "{}", "ok"),
            (400, invalid_key, "invalid_key"),
            (400, "secret", "rejected"),
            (403, "secret", "invalid_key"),
            (404, "secret", "rejected"),
            (429, "secret", "rate_limited"),
            (503, "secret", "server"),
        ] {
            let server = MockServer::start().await;
            let respond = ResponseTemplate::new(code).insert_header("Retry-After", "7").set_body_string(body);
            Mock::given(method("GET"))
                .and(path("/v1beta/models/gemini-transcribe-1"))
                .and(header("x-goog-api-key", "synthetic-key"))
                .respond_with(respond.clone())
                .expect(2)
                .mount(&server)
                .await;
            Mock::given(method("POST")).respond_with(respond).mount(&server).await;
            let client = ProviderClient::new(profile(&server), Some("synthetic-key".into())).unwrap();
            let checked = client.test_connection().await;
            assert_eq!(checked.as_ref().err().map_or("ok", ProviderError::code), expected);
            client.warm_up().await;
            if code != 200 {
                let audio = encode(&[0.1; 16_000], AudioFormat::Wav).unwrap();
                let request = TranscribeRequest { audio: &audio, audio_ms: 1000, prompt: None, keywords: &[] };
                let error = client.transcribe(&request).await.unwrap_err();
                assert_eq!(error.code(), expected);
                assert!(!error.to_string().contains("secret"));
                assert_eq!(error.retry_after().map(|d| d.as_secs()), (code == 429).then_some(7));
            }
        }
    }

    #[tokio::test]
    async fn redirects_never_forward_credentials_or_audio() {
        let server = MockServer::start().await;
        let destination = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(307).insert_header("Location", destination.uri()))
            .mount(&server)
            .await;
        let client = Gemini::new(profile(&server), Some("synthetic-key".into())).unwrap();
        let audio = encode(&[0.1; 16_000], AudioFormat::Wav).unwrap();
        let request = TranscribeRequest { audio: &audio, audio_ms: 1000, prompt: None, keywords: &[] };
        assert!(matches!(client.transcribe(&request).await, Err(ProviderError::Http { status: 307, .. })));
        assert!(destination.received_requests().await.unwrap().is_empty());
    }
}
