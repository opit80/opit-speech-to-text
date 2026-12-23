//! Keeps a proofread transcript faithful to the dictation. A model edit survives only when it
//! sounds like the words it replaces; dropped, invented and moved words are undone.

use crate::rules::numbers::spell_integers;
use crate::text::{fold, upper_first};

/// Above this many word pairs the comparison costs more than it is worth.
const MAX_CELLS: usize = 16_000_000;

enum Span<'a> {
    /// The word as spoken and as edited: only case and punctuation can differ.
    Same(Word<'a>, Word<'a>),
    Edit(Vec<Word<'a>>, Vec<Word<'a>>),
}

/// A word with the whitespace in front of it, so paragraph breaks from the model are kept.
#[derive(Clone, Copy)]
struct Word<'a> {
    space: &'a str,
    text: &'a str,
}

pub(super) fn restore(input: &str, answer: &str, language: &str) -> String {
    let (spoken, edited) = (split(input), split(answer));
    if spoken.len().saturating_mul(edited.len()) > MAX_CELLS {
        return answer.into();
    }
    let turkish = language == "tr";
    let spans = align(&spoken, &edited);
    let mut out = String::with_capacity(answer.len());
    // A restored word took the capital letter of the sentence start behind it.
    let mut lower_next = false;
    for (index, span) in spans.iter().enumerate() {
        match span {
            Span::Same(old, new) => {
                if std::mem::take(&mut lower_next) {
                    let rest = new.text.chars().next().map_or("", |c| &new.text[c.len_utf8()..]);
                    push(&mut out, new.space, &format!("{}{rest}", old.text.chars().next().unwrap_or_default()));
                } else {
                    push(&mut out, new.space, new.text);
                }
            }
            Span::Edit(old, new) => {
                let kept: Vec<_> = old.iter().filter(|word| !is_hesitation(word.text)).copied().collect();
                let accepted = if new.iter().all(|word| key(word.text).is_empty()) {
                    is_stutter(&kept, &spans, index)
                } else {
                    sounds_alike(old, new, language) || sounds_alike(&kept, new, language)
                };
                if accepted {
                    new.iter().for_each(|word| push(&mut out, word.space, word.text));
                    continue;
                }
                let Some(last) = kept.len().checked_sub(1) else { continue };
                let starts_sentence = out.is_empty() || out.ends_with(['.', '!', '?', '…']);
                let next = match spans.get(index + 1) {
                    Some(Span::Same(old, new)) => is_upper(new.text) && !is_upper(old.text),
                    _ => false,
                };
                let capital = match new.first() {
                    Some(word) => is_upper(word.text),
                    None => next,
                };
                lower_next = starts_sentence && new.is_empty() && next;
                // The punctuation the model put before the gap belongs after the restored words.
                let ending = match (new.last(), index.checked_sub(1).map(|i| &spans[i])) {
                    (Some(word), _) => ending(word.text).to_owned(),
                    (None, Some(Span::Same(old, new))) if ending(old.text).is_empty() => {
                        let moved = ending(new.text).to_owned();
                        out.truncate(out.len() - moved.len());
                        moved
                    }
                    _ => String::new(),
                };
                for (n, word) in kept.iter().enumerate() {
                    let mut text = word.text.to_owned();
                    if n == 0 && starts_sentence && capital {
                        text = upper_first(&text, turkish);
                    }
                    if n == last && self::ending(&text).is_empty() {
                        text.push_str(&ending);
                    }
                    push(&mut out, word.space, &text);
                }
            }
        }
    }
    if edited.first().is_some_and(|word| is_upper(word.text)) { upper_first(&out, turkish) } else { out }
}

fn is_upper(text: &str) -> bool {
    text.chars().find(|c| c.is_alphanumeric()).is_some_and(char::is_uppercase)
}

fn ending(text: &str) -> &str {
    &text[text.trim_end_matches(['.', '!', '?', '…', ',', ';', ':']).len()..]
}

fn push(out: &mut String, space: &str, text: &str) {
    if !out.is_empty() {
        out.push_str(if space.is_empty() { " " } else { space });
    }
    out.push_str(text);
}

fn split(text: &str) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let mut rest = text.trim_end();
    while !rest.is_empty() {
        let start = rest.find(|c: char| !c.is_whitespace()).unwrap_or(rest.len());
        let end = rest[start..].find(char::is_whitespace).map_or(rest.len(), |i| start + i);
        words.push(Word { space: &rest[..start], text: &rest[start..end] });
        rest = &rest[end..];
    }
    words
}

/// Letters and digits only, without case or circumflex differences.
fn key(text: &str) -> String {
    fold(text)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| match c {
            'â' => 'a',
            'î' => 'i',
            'û' => 'u',
            _ => c,
        })
        .collect()
}

fn joined(words: &[Word]) -> String {
    words.iter().map(|word| key(word.text)).collect()
}

fn align<'a>(spoken: &[Word<'a>], edited: &[Word<'a>]) -> Vec<Span<'a>> {
    let left: Vec<_> = spoken.iter().map(|word| key(word.text)).collect();
    let right: Vec<_> = edited.iter().map(|word| key(word.text)).collect();
    let width = right.len() + 1;
    // Longest common subsequence of the remaining words.
    let mut common = vec![0_u16; (left.len() + 1) * width];
    for i in (0..left.len()).rev() {
        for j in (0..right.len()).rev() {
            common[i * width + j] = if left[i] == right[j] {
                common[(i + 1) * width + j + 1].saturating_add(1)
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut old, mut new) = (Vec::new(), Vec::new());
    let mut spans = Vec::new();
    while i < left.len() || j < right.len() {
        if i < left.len() && j < right.len() && left[i] == right[j] {
            if !old.is_empty() || !new.is_empty() {
                spans.push(Span::Edit(std::mem::take(&mut old), std::mem::take(&mut new)));
            }
            spans.push(Span::Same(spoken[i], edited[j]));
            i += 1;
            j += 1;
        } else if j == right.len() || (i < left.len() && common[(i + 1) * width + j] >= common[i * width + j + 1]) {
            old.push(spoken[i]);
            i += 1;
        } else {
            new.push(edited[j]);
            j += 1;
        }
    }
    if !old.is_empty() || !new.is_empty() {
        spans.push(Span::Edit(old, new));
    }
    spans
}

fn is_hesitation(word: &str) -> bool {
    let trimmed = word.trim_end_matches([',', '.', '…', '!', '?']);
    if trimmed.ends_with("--") || trimmed.starts_with("--") {
        return true;
    }
    let key = key(word);
    let only = |set: &str| key.chars().all(|c| set.contains(c));
    key.chars().count() >= 2 && (only("e") || only("i") || only("ö") || only("hm") || only("uh") || only("um"))
}

/// Dropping words is fine when they are repeated, or cut off, right next to the gap.
fn is_stutter(dropped: &[Word], spans: &[Span], index: usize) -> bool {
    let word_key = |span: &Span| match span {
        Span::Same(_, word) => Some(key(word.text)),
        Span::Edit(..) => None,
    };
    let text = joined(dropped);
    let count = dropped.len();
    let next: Vec<_> = spans[index + 1..].iter().map_while(word_key).take(count).collect();
    let mut previous: Vec<_> = spans[..index].iter().rev().map_while(word_key).take(count).collect();
    previous.reverse();
    text.is_empty()
        || next.concat() == text
        || previous.concat() == text
        || (count == 1 && text.chars().count() <= 3 && next.first().is_some_and(|word| word.starts_with(&text)))
}

fn sounds_alike(old: &[Word], new: &[Word], language: &str) -> bool {
    let spelled = |words: &[Word]| {
        let text = words.iter().map(|word| word.text).collect::<Vec<_>>().join(" ");
        key(&spell_integers(&text, language).0)
    };
    let (old_key, new_key) = (joined(old), joined(new));
    if old_key.is_empty() {
        return false;
    }
    if old_key == new_key || spelled(old) == spelled(new) {
        return true;
    }
    let (old, new) = (sound(&old_key), sound(&new_key));
    // `c` is /dʒ/ in Turkish and usually /k/ in English.
    let hard = |text: &[char]| text.iter().map(|c| if *c == 'c' { 'k' } else { *c }).collect::<Vec<_>>();
    let distance = distance(&old, &new).min(distance(&hard(&old), &hard(&new)));
    distance * 2 <= old.len().max(new.len())
}

/// A rough phonetic form shared by Turkish and English spellings.
fn sound(key: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    let mut chars = key.chars().peekable();
    while let Some(c) = chars.next() {
        let digraph = match (c, chars.peek()) {
            ('s', Some('h')) => Some('s'),
            ('c', Some('h')) => Some('c'),
            ('p' | 'g', Some('h')) => Some('f'),
            ('c', Some('k')) => Some('k'),
            _ => None,
        };
        if digraph.is_some() {
            chars.next();
        }
        let mapped = digraph.unwrap_or(match c {
            'ş' => 's',
            'ç' | 'j' => 'c',
            'ğ' => 'g',
            'ö' => 'o',
            'ü' => 'u',
            'w' => 'v',
            'q' => 'k',
            _ => c,
        });
        for c in if mapped == 'x' { vec!['k', 's'] } else { vec![mapped] } {
            if out.last() != Some(&c) {
                out.push(c);
            }
        }
    }
    out
}

fn distance(left: &[char], right: &[char]) -> usize {
    let mut row: Vec<_> = (0..=right.len()).collect();
    for (i, a) in left.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, b) in right.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(a != b)).min(above + 1).min(row[j] + 1);
            diagonal = above;
        }
    }
    row[right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr(input: &str, answer: &str) -> String {
        restore(input, answer, "tr")
    }

    #[test]
    fn misheard_words_punctuation_and_case_are_accepted() {
        for (input, answer) in [
            ("leyahut öyle değil ama", "Layout öyle değil ama."),
            ("cloud kod ile branch aç ve komut at", "Claude Code ile branch aç ve commit at."),
            ("kod eks ajanına söyle", "Codex ajanına söyle."),
            ("sub agent'lara ver", "Subagent'lara ver."),
            ("ayda üç bin lira", "Ayda 3000 lira."),
            ("önce yediğini al", "Önce yedeğini al."),
            ("dosyayı kapa", "Dosyayı kapat."),
        ] {
            assert_eq!(tr(input, answer), answer);
        }
        assert_eq!(restore("open a pool request", "Open a pull request.", "en"), "Open a pull request.");
    }

    #[test]
    fn dropped_moved_replaced_and_invented_words_are_undone() {
        assert_eq!(tr("iki değil pardon üç gün", "İki değil, üç gün."), "İki değil pardon, üç gün.");
        assert_eq!(tr("yani şu an çalışıyor mu", "Şu an çalışıyor mu?"), "Yani şu an çalışıyor mu?");
        assert_eq!(tr("mantıklı mı peki", "Peki, mantıklı mı?"), "Mantıklı mı peki?");
        assert_eq!(tr("ceza kesilmesi onanıyor", "Ceza kesilmesi öngörülüyor."), "Ceza kesilmesi onanıyor.");
        assert_eq!(tr("iade faturası", "İade faturası kesilmesi gerekir."), "İade faturası");
        assert_eq!(restore("iPhone kills it like now", "iPhone kills it.", "en"), "iPhone kills it like now.");
        assert_eq!(tr("bunu HY4 yapsın", "Bunu Claude yapsın."), "Bunu HY4 yapsın.");
    }

    #[test]
    fn hesitations_stutters_and_cut_off_words_may_go() {
        assert_eq!(tr("eee, şu menüyü, menüyü küçült", "Şu menüyü küçült."), "Şu menüyü küçült.");
        assert_eq!(tr("bu i-iade kom-- komik", "Bu iade komik."), "Bu iade komik.");
        assert_eq!(tr("be ben geldim", "Ben geldim."), "Ben geldim.");
        // A hesitation goes even when the edit around it is refused.
        assert_eq!(tr("bunu ııı sil", "Bunu hemen sil."), "Bunu sil.");
    }

    #[test]
    fn paragraph_breaks_survive_and_long_texts_are_left_alone() {
        assert_eq!(
            tr("birinci konu bu ikinci konu şu", "Birinci konu bu.\n\nİkinci konu şu."),
            "Birinci konu bu.\n\nİkinci konu şu."
        );
        let long = "kelime ".repeat(5000);
        assert!(tr(&long, &long.replace("kelime", "başka")).starts_with("başka"));
        assert_eq!(tr("", "metin"), "");
    }
}
