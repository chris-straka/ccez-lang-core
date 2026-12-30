//! A selected span and the single sentence used as a vocabulary cue.
//! Desktop and Android selection positions count UTF-16 code units.
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

pub const MAX_TERM: usize = 64;
pub const MAX_SNIPPET: usize = 8_000;
const MAX_SENTENCE: usize = 360;

fn boundary(c: char) -> bool {
    matches!(
        c,
        '.' | '?' | '!' | '。' | '！' | '？' | '…' | '\n' | '\r' | '؟' | '।'
    )
}

fn compact(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn key(s: &str) -> String {
    s.nfc()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn cue(before: &str, term: &str, after: &str) -> Option<Value> {
    let term = compact(term);
    if term.is_empty() || term.chars().count() > 100 || term.chars().any(char::is_control) {
        return None;
    }
    let left = before.rsplit(boundary).next().unwrap_or("");
    let right = after.split_inclusive(boundary).next().unwrap_or("");
    // Keep the actual tap while normalizing spaces. Re-finding the spelling
    // afterwards is ambiguous when a sentence contains the same word twice.
    let mut prefix = compact(left);
    if !prefix.is_empty() && left.ends_with(char::is_whitespace) {
        prefix.push(' ');
    }
    let mut suffix = compact(right);
    if !suffix.is_empty() && right.starts_with(char::is_whitespace) {
        suffix.insert(0, ' ');
    }
    // A long sentence still has useful context. Share the available space
    // between both sides and give unused space to the longer one.
    let room = MAX_SENTENCE - term.chars().count();
    let keep_left = (room / 2).max(room.saturating_sub(suffix.chars().count()));
    let skip = prefix.chars().count().saturating_sub(keep_left);
    let left: String = prefix.chars().skip(skip).collect();
    let left = left.trim_start();
    let right: String = suffix.chars().take(room - left.chars().count()).collect();
    let sentence = format!("{left}{term}{}", right.trim_end());
    if sentence.chars().any(char::is_control) || key(&sentence) == key(&term) {
        return None;
    }
    Some(json!({"term":term, "sentence":sentence,"start":left.encode_utf16().count()}))
}

/// Extract one sentence when the app only knows the surface form.
/// Never substitute the headword for a missing surface form.
pub fn usage(term: &str, text: &str) -> Option<Value> {
    let term = term.trim();
    if term.is_empty() || term.chars().any(char::is_control) {
        return None;
    }
    let needle = term.to_lowercase();
    let matches = |line: &str| {
        let line = line.to_lowercase();
        // Do not treat "au" in "aussi" as the chosen word. A word in
        // Chinese or Japanese need not have whitespace on either side.
        let joined = |a: Option<char>, b: Option<char>| {
            let latin = |c: char| c.is_alphabetic() && (c as u32) < 0x530;
            a.is_some_and(latin) && b.is_some_and(latin)
        };
        line.match_indices(&needle).any(|(i, _)| {
            !joined(line[..i].chars().next_back(), needle.chars().next())
                && !joined(
                    needle.chars().next_back(),
                    line[i + needle.len()..].chars().next(),
                )
        })
    };
    for line in text.split_inclusive(boundary) {
        let line = compact(line);
        if matches(&line)
            && line.chars().count() <= MAX_SENTENCE
            && !line.chars().any(char::is_control)
            && key(&line) != key(term)
        {
            return Some(json!({"term": term, "sentence": line}));
        }
    }
    None
}

/// Resolve a half-open selection. The cue's start is relative to its compact
/// sentence in UTF-16 units. Invalid offsets, including split surrogate
/// pairs, must never silently learn a different occurrence.
pub fn selected(text: &str, start: usize, end: usize) -> Option<(String, Option<Value>)> {
    if start >= end {
        return None;
    }
    let mut offset = 0;
    let mut first = None;
    for (i, c) in text.char_indices() {
        if offset == start {
            first = Some(i);
        }
        offset += c.len_utf16();
        if offset > end {
            return None;
        }
        if offset == end {
            let a = first?;
            let b = i + c.len_utf8();
            let term = text[a..b].trim();
            if !term.chars().any(char::is_alphabetic)
                || term.chars().count() > MAX_TERM
                || term.chars().any(char::is_control)
                || term.contains(boundary)
            {
                return None;
            }
            let pos = a + text[a..b].len() - text[a..b].trim_start().len();
            return Some((
                compact(term),
                cue(&text[..pos], term, &text[pos + term.len()..]),
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_right_occurrence_and_sentence() {
        let line = "📚 Je dépose un sac. Je dépose Paul. Ensuite je pars.";
        let start = line[..line.rfind("dépose").unwrap()].encode_utf16().count();
        let (word, context) = selected(line, start, start + 6).unwrap();
        assert_eq!(word, "dépose");
        assert_eq!(context.unwrap()["sentence"], "Je dépose Paul.");
        assert!(selected(line, 1, 5).is_none());
        assert!(selected(line, 0, 1).is_none());
        assert!(selected(line, 2, 900).is_none());
        assert!(selected("a. b", 0, 4).is_none());
    }
    #[test]
    fn a_long_sentence_keeps_the_exact_tap_and_its_neighbours() {
        let text = format!(
            "Avant. {}Le sens du mot 🎬 je   me sens bien {}. Après.",
            "à ".repeat(240),
            "ici ".repeat(120)
        );
        for at in [text.find("sens").unwrap(), text.rfind("sens").unwrap()] {
            let start = text[..at].encode_utf16().count();
            let (_, cue) = selected(&text, start, start + 4).unwrap();
            let cue = cue.unwrap();
            let sentence = cue["sentence"].as_str().unwrap();
            assert!(sentence.chars().count() <= MAX_SENTENCE);
            assert!(sentence.contains("Le sens du mot 🎬 je me sens bien"));
            let tapped = if at == text.find("sens").unwrap() {
                sentence.find("sens")
            } else {
                sentence.rfind("sens")
            }
            .unwrap();
            assert_eq!(cue["start"], sentence[..tapped].encode_utf16().count());
        }
    }
    #[test]
    fn phrases_and_unspaced_scripts() {
        assert_eq!(
            selected("la foule", 0, 8).unwrap(),
            ("la foule".to_string(), None)
        );
        assert_eq!(
            usage("東京", "前。東京に行く。次。").unwrap()["sentence"],
            "東京に行く。"
        );
        assert_eq!(
            usage("foule", "Avant. La foule   part. Après.").unwrap()["sentence"],
            "La foule part."
        );
        assert!(usage("foule", "FOULE!").is_none());
        assert_eq!(
            usage("au", "Il vient aussi. On va au parc.").unwrap()["sentence"],
            "On va au parc."
        );
        assert!(usage("foule", &format!("la foule {}", "a".repeat(360))).is_none());
    }
}
