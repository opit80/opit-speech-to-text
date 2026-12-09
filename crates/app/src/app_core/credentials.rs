use std::sync::{Arc, PoisonError};

use opit_core::provider::{Profile, ProviderClient};
use tracing::info;

use super::types::{credential_in_use, credential_ref_taken};
use super::{AppCore, CommandError, KeyOwner};

impl AppCore {
    // ----- API keys -----

    pub fn has_api_key(&self, key_ref: &str) -> Result<bool, CommandError> {
        Ok(self.platform.secrets.get(key_ref)?.is_some_and(|k| !k.trim().is_empty()))
    }

    pub fn set_api_key(&self, owner: &KeyOwner, key_ref: &str, key: &str) -> Result<(), CommandError> {
        let key = key.trim();
        if key_ref.trim().is_empty() || key.is_empty() {
            return Err(CommandError::new("invalid_input", "the key and its name must not be empty"));
        }
        let _guard = self.config_lock.lock().unwrap_or_else(PoisonError::into_inner);
        if credential_ref_taken(&self.config(), key_ref, Some(owner)) {
            return Err(credential_in_use());
        }
        self.platform.secrets.set(key_ref, key)?;
        info!(key_ref, "API key stored");
        Ok(())
    }

    pub fn delete_api_key(&self, key_ref: &str, owner: Option<&KeyOwner>) -> Result<(), CommandError> {
        let _guard = self.config_lock.lock().unwrap_or_else(PoisonError::into_inner);
        if credential_ref_taken(&self.config(), key_ref, owner) {
            return if owner.is_some() { Err(credential_in_use()) } else { Ok(()) };
        }
        self.platform.secrets.delete(key_ref)?;
        info!(key_ref, "API key deleted");
        Ok(())
    }

    pub(super) fn profile_test_key(&self, profile: &Profile) -> Result<Option<String>, CommandError> {
        let Some(key_ref) = &profile.api_key_ref else { return Ok(None) };
        let _guard = self.config_lock.lock().unwrap_or_else(PoisonError::into_inner);
        let config = self.config();
        let owner = KeyOwner::Profile { id: profile.id.clone() };
        if credential_ref_taken(&config, key_ref, Some(&owner)) {
            return Err(credential_in_use());
        }
        if owner.key_ref(&config) != Some(key_ref) {
            return Ok(None);
        }
        Ok(self.platform.secrets.get(key_ref)?)
    }

    /// Tests with a supplied key or the credential owned by the saved profile.
    pub async fn test_connection(
        self: &Arc<Self>,
        profile: Profile,
        api_key: Option<String>,
    ) -> Result<(), CommandError> {
        if profile.provider == opit_core::provider::ProviderKind::LocalWhisper {
            return Ok(self.local.test(&profile).await?);
        }
        let (profile, key) = if api_key.is_some() {
            (profile, api_key)
        } else {
            let core = self.clone();
            tokio::task::spawn_blocking(move || {
                let key = core.profile_test_key(&profile)?;
                Ok::<_, CommandError>((profile, key))
            })
            .await
            .map_err(|_| CommandError::new("unavailable", "the operation stopped unexpectedly"))??
        };
        let client = ProviderClient::new(profile, key)?;
        Ok(client.test_connection().await?)
    }

    /// Resolve credentials and snapshot glossary on a blocking worker before the test request.
    pub fn cleanup_test_client(
        &self,
        mut config: opit_core::cleanup::CleanupConfig,
    ) -> Result<(opit_core::cleanup::CleanupClient, opit_core::cleanup::CleanupPrompt, String, String), CommandError>
    {
        use opit_core::cleanup::{CleanupClient, CleanupError, system_prompt};
        config.normalize_styles();
        let settings = self.settings.current();
        if config.active_style_id == "raw" {
            config.active_style_id = "clean".into();
        }
        let key = match &config.api_key_ref {
            Some(key_ref) => {
                self.platform.secrets.get(key_ref).map_err(|_| CommandError::from(CleanupError::MissingKey))?
            }
            None => None,
        };
        let language = if settings.lang == crate::i18n::Lang::Tr { "tr" } else { "en" };
        let system = system_prompt(&config, language, &settings.rules, &settings.config.rules.prompt_context);
        let sample = if language == "tr" {
            "ee bugün bugün toplantı var saat üçte başlayacak"
        } else {
            "um today today we have a meeting it starts at three"
        };
        let style = settings.lang.style_name(&config.active_style());
        let client = CleanupClient::new(config, key)?;
        Ok((client, system, sample.into(), style))
    }
}
