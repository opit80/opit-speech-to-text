//! Conservative checks for model replies that replace the dictated text.

use crate::text::{fold, is_word_char};

pub(super) enum Rejection {
    Framing = 1,
    MetaReply,
    Answered,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Meta {
    MissingTranscript,
    RequestsTranscript,
    GlossaryInstruction,
    TranscriptCommentary,
    AttributedMessage,
}

pub(super) fn check(input: &str, answer: &str, prompt_style: bool) -> Result<(), Rejection> {
    let original = fold(input);
    let edited = fold(answer);
    let mut original_meta: Vec<_> = meta_clauses(&original, prompt_style).collect();
    for kind in meta_clauses(&edited, prompt_style) {
        let Some(index) = original_meta.iter().position(|original| *original == kind) else {
            return Err(Rejection::MetaReply);
        };
        original_meta.swap_remove(index);
    }

    // Ordinary paraphrases, including corrections with no exact word in common,
    // pass unless there is evidence of both a change in intent and an answer.
    if is_question_or_request(&original) && !is_question_or_request(&edited) {
        let added_reply = reply_phrase(&edited) && !reply_phrase(&original);
        let expanded = answer.chars().count() > input.chars().count().saturating_mul(2);
        if added_reply || (expanded && !enough_aligned_words(&words(&original), &words(&edited))) {
            return Err(Rejection::Answered);
        }
    }
    Ok(())
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c| !is_word_char(c)).filter(|word| !word.is_empty()).collect()
}

fn meta_clauses(text: &str, prompt_style: bool) -> impl Iterator<Item = Meta> + '_ {
    text.split(['.', '!', '?', ';', '\n', ':', ',']).flat_map(move |clause| {
        let clause = clause.replace("n't", " not").replace("n’t", " not");
        let words = words(&clause);
        let transcript = words.iter().any(|word| {
            english_transcript(word) || matches!(*word, "döküm" | "dökümü" | "dökümün" | "dökümünü" | "dökümde")
        }) || words.windows(2).any(|pair| pair[0] == "konuşma" && pair[1].starts_with("metn"))
            || words.windows(4).any(|phrase| phrase == ["word", "for", "word", "record"]);
        let glossary =
            words.iter().any(|word| matches!(*word, "glossary" | "glossaries") || word.starts_with("sözlük"));
        [
            (transcript && missing_transcript(&words), Meta::MissingTranscript),
            (transcript && transfer_request(&words), Meta::RequestsTranscript),
            (prompt_style && glossary && glossary_instruction(&words), Meta::GlossaryInstruction),
            (prompt_style && transcript && transcript_commentary(&words), Meta::TranscriptCommentary),
            (prompt_style && attribution_label(&words), Meta::AttributedMessage),
        ]
        .into_iter()
        .filter_map(|(found, kind)| found.then_some(kind))
    })
}

fn english_transcript(word: &str) -> bool {
    matches!(word, "transcript" | "transcripts" | "transcription")
}

fn missing_transcript(words: &[&str]) -> bool {
    let supplied = |word| matches!(word, "provided" | "supplied" | "given" | "shared" | "sent" | "received");
    for (index, word) in words.iter().enumerate() {
        if english_transcript(word) {
            let following = &words[index + 1..];
            let mut predicate = following
                .iter()
                .copied()
                .skip_while(|word| matches!(*word, "is" | "are" | "was" | "were" | "has" | "have" | "been" | "still"));
            let first = predicate.next();
            let absent = matches!(first, Some("missing" | "absent" | "unavailable"));
            let not_supplied = first == Some("not") && predicate.find(|word| *word != "been").is_some_and(supplied);
            let not_present = index > 0 && words[index - 1] == "no" && (first.is_none() || first.is_some_and(supplied));
            if absent || not_supplied || not_present {
                return true;
            }
        }
        if [
            "paylaşilmad",
            "paylaşilmam",
            "sağlanmad",
            "sağlanmam",
            "verilmed",
            "verilmem",
            "gönderilmed",
            "gönderilmem",
        ]
        .iter()
        .any(|stem| word.starts_with(stem))
        {
            return true;
        }
    }
    false
}

fn transfer_request(words: &[&str]) -> bool {
    let mut start = words;
    if let [modal, "you", rest @ ..] = start
        && matches!(*modal, "can" | "could" | "will" | "would")
    {
        start = rest;
    }
    let start = start.strip_prefix(&["please"]).unwrap_or(start);
    start.first().is_some_and(|word| matches!(*word, "provide" | "supply" | "share" | "send" | "forward" | "upload"))
        || words.iter().any(|word| {
            matches!(
                *word,
                "gönder"
                    | "gönderin"
                    | "gönderiniz"
                    | "paylaş"
                    | "paylaşin"
                    | "paylaşiniz"
                    | "sağla"
                    | "sağlayin"
                    | "sağlayiniz"
                    | "gönderirseniz"
                    | "paylaşirsaniz"
            )
        })
        || (words.iter().any(|word| matches!(*word, "gönderir" | "paylaşir" | "yollar" | "iletir"))
            && words.iter().any(|word| matches!(*word, "misin" | "misiniz" | "musun" | "musunuz")))
}

fn glossary_instruction(words: &[&str]) -> bool {
    let spellings = words.iter().any(|word| word.starts_with("yazim") || matches!(*word, "spellings" | "spelling"));
    let preference = words.iter().any(|word| matches!(*word, "prefer" | "preferred" | "tercih"));
    (spellings && preference) || words.windows(3).any(|phrase| phrase == ["using", "the", "glossary"])
}

fn transcript_commentary(words: &[&str]) -> bool {
    words.windows(3).any(|phrase| phrase == ["no", "special", "terms"] || phrase == ["no", "technical", "terms"])
        || words.windows(3).any(|phrase| phrase[..2] == ["özel", "terim"] && phrase[2].starts_with("bulunma"))
}

fn attribution_label(words: &[&str]) -> bool {
    matches!(
        words.strip_prefix(&["the"]).unwrap_or(words),
        ["user" | "speaker", "message"]
            | ["user" | "speaker", "s", "message"]
            | ["kullanici" | "kullanicinin" | "konuşmaci" | "konuşmacinin", "mesaji"]
    )
}

fn is_question_or_request(text: &str) -> bool {
    // Question marks and direct wording both matter: ASR may omit punctuation.
    text.contains('?')
        || text.split(['.', ';', '!', '\n', ':']).any(|clause| {
            let words = words(clause);
            match words.as_slice() {
                ["what" | "why" | "how" | "when" | "where" | "who" | "please", _, ..]
                | ["can" | "could" | "would" | "will", "you" | "we" | "i", ..]
                | ["tell" | "show" | "give", "me", ..]
                | ["write" | "create" | "explain" | "send" | "summarize" | "list", _, ..]
                | ["i", "need" | "want", _, ..]
                | ["i", "d", "like", ..] => true,
                _ => {
                    words.iter().any(|word| {
                        matches!(
                            *word,
                            "lütfen"
                                | "misin"
                                | "misiniz"
                                | "musun"
                                | "musunuz"
                                | "mü"
                                | "mi"
                                | "mu"
                                | "gönderin"
                                | "yazin"
                                | "açiklayin"
                                | "listeleyin"
                        )
                    }) || (!words.contains(&"diye")
                        && words.iter().any(|word| matches!(*word, "neden" | "niye" | "nasil")))
                }
            }
        })
}

fn reply_phrase(text: &str) -> bool {
    let words = words(text);
    matches!(words.first().copied(), Some("sure" | "certainly" | "elbette" | "tabii"))
        || words.iter().any(|word| matches!(*word, "because" | "çünkü"))
        || words.windows(2).any(|pair| {
            matches!(
                pair,
                ["due", "to"]
                    | ["i", "ll" | "will"]
                    | ["here", "is" | "are"]
                    | ["olduğu" | "oldukları" | "olduklari", "için"]
            )
        })
}

fn enough_aligned_words(input: &[&str], answer: &[&str]) -> bool {
    let mut remaining = answer;
    let mut matched = 0;
    for word in input {
        if let Some(index) = remaining.iter().take(4).position(|other| similar_word(word, other)) {
            matched += 1;
            remaining = &remaining[index + 1..];
        }
    }
    matched * 2 >= input.len()
}

fn similar_word(left: &str, right: &str) -> bool {
    if left == right || left.chars().zip(right.chars()).take_while(|(a, b)| a == b).take(4).count() == 4 {
        return true;
    }
    let limit = left.chars().count().min(right.chars().count());
    if limit < 4 || left.len().max(right.len()) > 64 {
        return false;
    }
    // Small edit distances account for sound-alike spellings and ASR typos.
    let mut row: Vec<_> = (0..=right.chars().count()).collect();
    for (i, a) in left.chars().enumerate() {
        let mut diagonal = row[0];
        let mut left_cost = i + 1;
        row[0] = left_cost;
        for (cell, b) in row[1..].iter_mut().zip(right.chars()) {
            let above = *cell;
            left_cost = (diagonal + usize::from(a != b)).min(above + 1).min(left_cost + 1);
            *cell = left_cost;
            diagonal = above;
        }
    }
    row.last().copied().unwrap_or_default() <= if limit >= 7 { 2 } else { 1 }
}
