//! Every service OpenCode knows, from the models.dev catalogue. `scripts/update-cleanup-catalog.mjs`
//! writes the data; the app never downloads it.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::KEY_REF;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogService {
    pub id: String,
    pub name: String,
    /// Empty when the service has no API the app can use. `{NAME}` parts are filled in by the user.
    pub base_url: String,
    pub docs_url: String,
    /// Suggestions; any other model name is accepted too.
    pub models: Vec<String>,
    /// Models that reject a `temperature` setting.
    #[serde(skip_serializing)]
    fixed_temperature: Vec<String>,
    /// Models that answer without thinking first, or have no room for it in their output limit.
    #[serde(skip_serializing)]
    direct: Vec<String>,
    /// Thinking models that answer at once when asked with `reasoning_effort: "none"`.
    #[serde(skip_serializing)]
    no_thinking: Vec<String>,
    /// None for programs on this computer, which need no key.
    #[serde(default)]
    pub api_key_ref: Option<String>,
}

static CATALOG: LazyLock<Vec<CatalogService>> = LazyLock::new(|| {
    // Built-in data; the tests parse it.
    let mut services: Vec<CatalogService> = serde_json::from_str(include_str!("catalog.json")).unwrap_or_default();
    for service in &mut services {
        if service.base_url.starts_with("https://") || service.base_url.starts_with('{') {
            service.api_key_ref = Some(key_ref(&service.id));
        }
    }
    services
});

/// Where the key of a service is stored; shared with the preset of the same id.
pub(super) fn key_ref(id: &str) -> String {
    if id == "baseten" { KEY_REF.into() } else { format!("cleanup-{id}") }
}

pub fn catalog() -> &'static [CatalogService] {
    &CATALOG
}

fn services_at(base_url: &str) -> impl Iterator<Item = &'static CatalogService> {
    let base_url = base_url.trim().trim_end_matches('/');
    catalog().iter().filter(move |s| s.base_url == base_url)
}

/// Whether a request must leave the sampling temperature to the service.
pub(super) fn fixed_temperature(base_url: &str, model: &str) -> bool {
    services_at(base_url).any(|s| s.fixed_temperature.iter().any(|m| m == model.trim()))
}

/// Whether the model may think before it answers, which counts against the answer's token limit.
/// A model missing from a known service is probably newer than the list, so it may; nothing is
/// assumed about other servers.
pub(super) fn may_reason(base_url: &str, model: &str) -> bool {
    let mut services = services_at(base_url).peekable();
    services.peek().is_some() && services.all(|s| !s.direct.iter().any(|m| m == model.trim()))
}

/// Whether `reasoning_effort: "none"` is known to turn the model's thinking off.
pub(super) fn can_skip_thinking(base_url: &str, model: &str) -> bool {
    services_at(base_url).any(|s| s.no_thinking.iter().any(|m| m == model.trim()))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::cleanup::presets;

    #[test]
    fn every_service_is_usable_or_marked_as_unsupported() {
        assert!(catalog().len() > 300);
        let ids: HashSet<_> = catalog().iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), catalog().len());
        assert!(!ids.contains("local") && !ids.contains("custom"));
        for service in catalog() {
            let id = &service.id;
            assert!(id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-".contains(c)), "{id}");
            assert!(!service.name.trim().is_empty() && service.docs_url.starts_with("https://"), "{id}");
            if service.base_url.is_empty() {
                assert!(service.api_key_ref.is_none() && service.models.is_empty(), "{id}");
                continue;
            }
            let filled = service.base_url.replace("{NEON_AI_GATEWAY_BASE_URL}", "https://example.com");
            let url = reqwest::Url::parse(&filled.replace(['{', '}'], "").replace('_', "-")).unwrap();
            let on_device = matches!(url.host_str(), Some("127.0.0.1" | "localhost"));
            assert_eq!(url.scheme(), if on_device { "http" } else { "https" }, "{id}");
            assert_eq!(service.api_key_ref.is_none(), on_device, "{id}");
            assert!(!service.base_url.contains('$') && !service.base_url.ends_with('/'), "{id}");
        }
    }

    #[test]
    fn presets_and_catalogue_agree_on_address_and_key() {
        for preset in presets().iter().filter(|p| !["local", "custom"].contains(&p.id)) {
            let service = catalog().iter().find(|s| s.id == preset.id).unwrap();
            assert_eq!(service.base_url, preset.config.base_url);
            assert_eq!(service.api_key_ref, preset.config.api_key_ref);
        }
    }

    #[test]
    fn listed_services_may_reason_unless_the_model_is_known_not_to() {
        let fireworks = "https://api.fireworks.ai/inference/v1";
        assert!(may_reason(&format!("{fireworks}/ "), "accounts/fireworks/routers/deepseek-v4p1-flash-1017-ultrafast"));
        assert!(may_reason(fireworks, "a-model-newer-than-the-list"));
        assert!(!may_reason("https://api.openai.com/v1", " gpt-4.1-mini"));
        assert!(!may_reason("https://api.groq.com/openai/v1", "llama-3.1-8b-instant"));
        assert!(!may_reason("http://127.0.0.1:1/v1", "some-model"));
    }

    #[test]
    fn thinking_is_skipped_only_for_models_known_to_allow_it() {
        let fireworks = "https://api.fireworks.ai/inference/v1";
        let model = "accounts/fireworks/routers/deepseek-v4p1-flash-1017-ultrafast";
        assert!(can_skip_thinking(&format!("{fireworks}/ "), &format!(" {model}")));
        assert!(can_skip_thinking("https://api.groq.com/openai/v1", "qwen/qwen3.8-27b"));
        assert!(!can_skip_thinking("https://api.groq.com/openai/v1", "openai/gpt-oss-120b"));
        assert!(!can_skip_thinking("https://api.deepseek.com/v1", "deepseek-v4-flash"));
        assert!(!can_skip_thinking(fireworks, "a-model-newer-than-the-list"));
        assert!(!can_skip_thinking("http://127.0.0.1:1/v1", model));
    }

    #[test]
    fn temperature_is_left_out_only_for_models_that_reject_it() {
        let service = catalog().iter().find(|s| s.id == "openai").unwrap();
        assert!(fixed_temperature(&format!("{}/", service.base_url), &service.fixed_temperature[0]));
        assert!(!fixed_temperature(&service.base_url, "gpt-4.1-mini"));
        assert!(!fixed_temperature("http://127.0.0.1:1/v1", &service.fixed_temperature[0]));
    }
}
