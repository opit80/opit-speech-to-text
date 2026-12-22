use super::CleanupError;

pub fn strip_answer(answer: &str, input: &str) -> Result<String, CleanupError> {
    strip_transcript_answer(answer, input, editing_limit(input.chars().count()), &TranscriptFrame::for_input(input))
}

pub(super) fn editing_limit(input_chars: usize) -> usize {
    input_chars.saturating_mul(3).saturating_add(120)
}

pub(super) struct TranscriptFrame {
    pub(super) opening: String,
    pub(super) closing: String,
}

impl TranscriptFrame {
    pub(super) fn for_input(input: &str) -> Self {
        let mut variant = 0;
        loop {
            let tag = if variant == 0 { "transcript".into() } else { format!("transcript-{variant}") };
            let frame = Self { opening: format!("<{tag}>"), closing: format!("</{tag}>") };
            // Neither boundary may occur in the input, including a lone opening or closing tag.
            if !input.contains(&frame.opening) && !input.contains(&frame.closing) {
                return frame;
            }
            variant += 1;
        }
    }
}

pub(super) fn strip_transcript_answer(
    answer: &str,
    input: &str,
    limit: usize,
    frame: &TranscriptFrame,
) -> Result<String, CleanupError> {
    let input = input.trim();
    let preserve_fence = fenced_body(input).is_some();
    let preserve_quote = quoted_body(input).is_some();
    let mut answer = answer.trim();
    // Echoed frame markers make an enclosing wrapper unambiguously model-added.
    // Inside the frame, preserve a wrapper also found on the dictated input.
    let mut has_frame = answer.contains(&frame.opening) || answer.contains(&frame.closing);
    let mut removed_fence = false;
    let mut removed_quote = false;
    loop {
        if let Some(inner) = answer.strip_prefix(&frame.opening) {
            answer = inner.trim();
        } else if let Some(inner) = answer.strip_suffix(&frame.closing) {
            answer = inner.trim();
        } else if !removed_fence
            && (has_frame || !preserve_fence)
            && let Some(inner) = fenced_body(answer)
        {
            answer = inner;
            removed_fence = true;
        } else if !removed_quote
            && (has_frame || !preserve_quote)
            && let Some(inner) = quoted_body(answer)
        {
            answer = inner;
            removed_quote = true;
        } else {
            break;
        }
        has_frame = answer.contains(&frame.opening) || answer.contains(&frame.closing);
    }
    if has_frame {
        return Err(CleanupError::BadResponse);
    }
    checked_answer(answer, limit)
}

fn fenced_body(text: &str) -> Option<&str> {
    let inner = text.strip_prefix("```")?.strip_suffix("```")?;
    Some(match inner.split_once('\n') {
        Some((label, body)) if label.trim().chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')) => {
            body.trim()
        }
        _ => inner.trim(),
    })
}

fn quoted_body(text: &str) -> Option<&str> {
    [('"', '"'), ('\'', '\''), ('“', '”'), ('‘', '’')]
        .into_iter()
        .find_map(|(left, right)| Some(text.strip_prefix(left)?.strip_suffix(right)?.trim()))
}

fn checked_answer(answer: &str, limit: usize) -> Result<String, CleanupError> {
    if answer.is_empty() || answer.chars().count() > limit {
        return Err(CleanupError::BadResponse);
    }
    Ok(answer.into())
}

pub fn strip_answer_with_limit(answer: &str, limit: usize) -> Result<String, CleanupError> {
    let answer = answer.trim();
    let answer = fenced_body(answer).unwrap_or(answer);
    checked_answer(quoted_body(answer).unwrap_or(answer), limit)
}
