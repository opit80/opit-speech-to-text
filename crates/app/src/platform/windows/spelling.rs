//! Words the Windows spell checker does not know. It runs on this computer; nothing is sent anywhere.

use windows::Win32::Foundation::S_OK;
use windows::Win32::Globalization::{
    CORRECTIVE_ACTION_DELETE, ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::{HSTRING, PWSTR};

/// More than the overlay can show.
const MAX_CHARS: usize = 1_000;

/// Unknown words of `text`, each once. English words are accepted in every language, because they
/// are common in dictated technical text, and so are the user's own dictionary `terms`. Empty when
/// Windows has no dictionary for `language`. Blocks, so it needs a thread of its own.
pub(super) fn unknown_words(text: &str, language: &str, terms: &[String]) -> Vec<String> {
    // SAFETY: COM is initialized for this thread, every COM object is dropped before CoUninitialize.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let words = check(text, language, terms).unwrap_or_default();
        if initialized {
            CoUninitialize();
        }
        words
    }
}

fn check(text: &str, language: &str, terms: &[String]) -> windows::core::Result<Vec<String>> {
    let text: String = text.chars().take(MAX_CHARS).collect();
    // SAFETY: COM is initialized on this thread by the caller.
    let factory: ISpellCheckerFactory = unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)? };
    let Some(checker) = checker(&factory, language)? else { return Ok(Vec::new()) };
    let mut words = errors(&checker, &text)?;
    if primary(language) != "en"
        && let Some(english) = self::checker(&factory, "en")?
    {
        words.retain(|word| !errors(&english, word).is_ok_and(|found| found.is_empty()));
    }
    words.retain(|word| !is_term(word, terms));
    // Mostly unknown words mean that the text is in another language than expected.
    let total = text.split_whitespace().count();
    if words.len() >= 4 && words.len() * 2 > total {
        words.clear();
    }
    Ok(words)
}

fn primary(language: &str) -> String {
    language.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase()
}

/// The checker of `tr` is listed as `tr-TR`; English prefers the United States list.
fn checker(factory: &ISpellCheckerFactory, language: &str) -> windows::core::Result<Option<ISpellChecker>> {
    let wanted = primary(language);
    let mut tags = Vec::new();
    // SAFETY: the enumerator fills one string at a time, which is copied and then freed.
    unsafe {
        let supported = factory.SupportedLanguages()?;
        loop {
            let mut item = [PWSTR::null()];
            if supported.Next(&mut item, None) != S_OK || item[0].is_null() {
                break;
            }
            let tag = item[0].to_string().unwrap_or_default();
            CoTaskMemFree(Some(item[0].0.cast_const().cast()));
            if primary(&tag) == wanted {
                tags.push(tag);
            }
        }
        let tag = tags.iter().find(|tag| tag.as_str() == "en-US").or(tags.first());
        tag.map(|tag| factory.CreateSpellChecker(&HSTRING::from(tag))).transpose()
    }
}

fn errors(checker: &ISpellChecker, text: &str) -> windows::core::Result<Vec<String>> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut words: Vec<String> = Vec::new();
    // SAFETY: valid interfaces and out-pointers; the positions are checked against the text.
    unsafe {
        let found = checker.Check(&HSTRING::from(text))?;
        loop {
            let mut error: Option<ISpellingError> = None;
            if found.Next(&mut error) != S_OK {
                break;
            }
            let Some(error) = error else { break };
            // A repeated word is not an unknown one.
            if error.CorrectiveAction()? == CORRECTIVE_ACTION_DELETE {
                continue;
            }
            let start = error.StartIndex()? as usize;
            let word = wide.get(start..start + error.Length()? as usize).map(String::from_utf16_lossy);
            if let Some(word) = word.filter(|word| !words.contains(word)) {
                words.push(word);
            }
        }
    }
    Ok(words)
}

/// `GitHub'da` belongs to the term `GitHub`; terms may have several words.
fn is_term(word: &str, terms: &[String]) -> bool {
    let stem = |word: &str| word.split(['\'', '’']).next().unwrap_or_default().to_lowercase();
    let word = stem(word);
    terms.iter().flat_map(|term| term.split_whitespace()).any(|term| stem(term) == word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_are_known_with_their_endings() {
        let terms = ["GitHub".to_owned(), "Claude Code".to_owned()];
        assert!(is_term("GitHub'da", &terms) && is_term("claude", &terms) && is_term("Code’u", &terms));
        assert!(!is_term("Git", &terms) && !is_term("GitHub", &[]));
    }

    #[test]
    fn unknown_words_are_found_once_and_only_with_a_dictionary() {
        assert!(unknown_words("otomati kişaretleme", "xx", &[]).is_empty());
        // Windows installs the dictionaries with its languages, so a build server may lack them.
        let english = unknown_words("This sentense has one bad word, sentense", "en", &[]);
        assert!(english.is_empty() || english == ["sentense"], "{english:?}");
        let turkish = unknown_words(
            "Bu cümlede otomati kişaretleme var ama commit ve GitHub'da sorun yok",
            "tr",
            &["GitHub".into()],
        );
        assert!(turkish.is_empty() || turkish == ["otomati", "kişaretleme"], "{turkish:?}");
    }

    #[test]
    #[ignore = "needs the Turkish and English dictionaries of Windows"]
    fn turkish_text_is_marked_with_installed_dictionaries() {
        let check = |text: &str| unknown_words(text, "tr", &[]);
        assert_eq!(
            check("Bu cümlede otomati kişaretleme var ama commit atmak sorun değil"),
            ["otomati", "kişaretleme"]
        );
        for fine in [
            "Toplantıdan önce GitHub değişikliklerini kontrol edelim.",
            "Taslağı cuma öğleden sonraya kadar gönderebilir misin?",
            "Yarın saat 14:30'da Ankara'da buluşalım, 250 TL yeter.",
        ] {
            println!("{fine} -> {:?}", check(fine));
        }
    }

    #[test]
    fn a_text_in_another_language_is_not_marked() {
        let german = "Wir müssen morgen zusammen über die nächsten Schritte sprechen und entscheiden";
        assert!(unknown_words(german, "tr", &[]).is_empty());
    }
}
