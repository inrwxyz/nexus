use std::io::{self, BufRead, Write};

pub const WAKE_WORDS: &[&str] = &[
    "hey nexus",
    "ok nexus",
    "okay nexus",
    "hi nexus",
    "nexus",
    "hey jarvis",
    "ok jarvis",
    "okay jarvis",
    "hi jarvis",
    "jarvis",
    "hey nova",
    "ok nova",
    "okay nova",
    "hi nova",
    "nova",
];

pub fn ask(prompt: &str) -> String {
    print!("{prompt}");
    io::stdout().flush().ok();
    let mut s = String::new();
    io::stdin().lock().read_line(&mut s).ok();
    s
}

pub fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn strip_phrases(text: &str, phrases: &[&str]) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut ps: Vec<Vec<&str>> = phrases.iter().map(|p| p.split_whitespace().collect()).collect();
    ps.sort_by_key(|a| std::cmp::Reverse(a.len()));
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut hit = 0;
        for p in &ps {
            if !p.is_empty()
                && i + p.len() <= words.len()
                && p.iter().enumerate().all(|(k, w)| words[i + k] == *w)
            {
                hit = p.len();
                break;
            }
        }
        if hit > 0 {
            i += hit;
        } else {
            out.push(words[i]);
            i += 1;
        }
    }
    out.join(" ")
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Similarity score in 0.0..=1.0 between spoken text and a candidate app/window name.
pub fn score(query: &str, cand: &str) -> f64 {
    let q = norm(query);
    let c = norm(cand);
    if q.is_empty() || c.is_empty() {
        return 0.0;
    }
    if q == c {
        return 1.0;
    }
    let mut best = strsim::jaro_winkler(&q, &c);
    for w in c.split_whitespace() {
        best = best.max(strsim::jaro_winkler(&q, w));
    }
    if q.len() >= 3 && c.contains(&q) {
        best = best.max(0.95);
    }
    if c.len() >= 3 && q.contains(&c) {
        best = best.max(0.9);
    }
    best
}

pub fn pick(n: usize, f: impl Fn(usize) -> f64) -> Option<(usize, f64)> {
    (0..n)
        .map(|i| (i, f(i)))
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
}

pub fn is_only_wake_words(text: &str) -> bool {
    let mut rest = norm(text);
    for &ww in WAKE_WORDS {
        rest = rest.replace(ww, " ");
    }
    rest.split_whitespace().next().is_none()
}

pub fn canonical_wake_word(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "jarvis" | "hey jarvis" => "jarvis",
        "nova" | "hey nova" => "nova",
        _ => "nexus",
    }
}

/// Active wake variants:
/// - `prefixed`: safe to detect anywhere in a sentence (e.g. "hey jarvis", "ok nexus").
/// - `bare`: only allowed at the very start of speech (`start == 0`) or standalone, preventing false mid-sentence chatter triggers.
fn active_wake_variants(chosen: &str) -> (&'static [&'static str], &'static [&'static str], &'static str) {
    match canonical_wake_word(chosen) {
        "jarvis" => (
            &[
                "hey jarvis",
                "ok jarvis",
                "okay jarvis",
                "hi jarvis",
                "hai jarvis",
                "he jarvis",
                "a jarvis",
                "o jarvis",
                "hey jarvish",
                "ok jarvish",
                "hey jarves",
                "ok jarves",
                "hey jervis",
                "ok jervis",
                "hey jarviz",
                "ok jarviz",
                "hey jar vis",
                "ok jar vis",
                "hey jar was",
                "hey service",
                "hai service",
                "he service",
                "ok service",
                "hey java",
                "ok java",
                "hey jarvus",
                "ok jarvus",
                "hey job is",
                "hey harvest",
                "hey darvis",
                "hey charvis",
                "hey harvis",
                "ok harvis",
                "hey travis",
                "ok travis",
                "hey jharvis",
            ],
            &[
                "jarvis", "jarvish", "jarves", "jervis", "jarviz", "jharvis", "jar vis",
                "jar was", "darvis", "charvis", "harvis", "travis", "tarvis",
            ],
            "jarvis",
        ),
        "nova" => (
            &[
                "hey nova",
                "ok nova",
                "okay nova",
                "hi nova",
                "hey noah",
                "ok noah",
                "okay noah",
            ],
            &["nova"],
            "nova",
        ),
        _ => (
            &[
                "hey nexus",
                "ok nexus",
                "okay nexus",
                "hi nexus",
                "hey nexas",
                "ok nexas",
                "hey nexis",
                "ok nexis",
                "hey next us",
                "ok next us",
            ],
            &["nexus", "nexas", "nexis"],
            "nexus",
        ),
    }
}

pub fn find_word_phrase(haystack: &str, phrase: &str) -> Option<(usize, usize)> {
    let mut offset = 0usize;
    while let Some(pos) = haystack[offset..].find(phrase) {
        let start = offset + pos;
        let end = start + phrase.len();
        let left_ok = start == 0 || haystack.as_bytes()[start - 1] == b' ';
        let right_ok = end == haystack.len() || haystack.as_bytes()[end] == b' ';
        if left_ok && right_ok {
            return Some((start, end));
        }
        offset = start + phrase.len().max(1);
    }
    None
}

pub fn extract_command(
    raw_text: &str,
    require_wake_word: bool,
    chosen_wake_word: &str,
) -> Option<String> {
    extract_command_with_mode(raw_text, require_wake_word, chosen_wake_word, false)
}

/// When `strict_prefix_only` is true (e.g. speaker audio active), only explicit prefixed
/// wake phrases ("hey nexus", "ok jarvis", "hey nova") are accepted to eliminate accidental bleed triggers.
pub fn extract_command_with_mode(
    raw_text: &str,
    require_wake_word: bool,
    chosen_wake_word: &str,
    strict_prefix_only: bool,
) -> Option<String> {
    let lower = raw_text.to_lowercase();
    let cleaned: String = lower
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut norm_text = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");

    if !require_wake_word {
        return Some(norm_text);
    }

    let (prefixed, bare, primary_key) = active_wake_variants(chosen_wake_word);
    let mut matched = false;

    // 1. Explicit prefixed phrase anywhere at start (highest confidence).
    for &ww in prefixed {
        if norm_text == ww {
            norm_text.clear();
            matched = true;
            break;
        }
        if let Some((start, end)) = find_word_phrase(&norm_text, ww) {
            if start == 0 {
                norm_text = norm_text[end..].trim().to_string();
                matched = true;
                break;
            }
        }
    }

    // 2. Bare wake word ONLY allowed when spoken cleanly at the start (unless speaker bleed strict mode).
    if !matched && !strict_prefix_only {
        for &ww in bare {
            if norm_text == ww {
                norm_text.clear();
                matched = true;
                break;
            }
            if let Some((start, end)) = find_word_phrase(&norm_text, ww) {
                if start == 0 {
                    norm_text = norm_text[end..].trim().to_string();
                    matched = true;
                    break;
                }
            }
        }
    }

    // 3. Mid-sentence match: prefixed greetings only (never bare single words buried inside random talk).
    if !matched {
        for &ww in prefixed {
            if let Some((_, end)) = find_word_phrase(&norm_text, ww) {
                norm_text = norm_text[end..].trim().to_string();
                matched = true;
                break;
            }
        }
    }

    // 4. Fuzzy match on initial 1 or 2 words (restores v2.0.7 responsiveness while keeping
    // strict prefix mode active whenever external speakers are playing audio).
    if !matched && !strict_prefix_only {
        let words: Vec<&str> = norm_text.split_whitespace().collect();
        if !words.is_empty() && primary_key.len() >= 4 {
            let sc0 = if words[0].len() >= 4 {
                strsim::jaro_winkler(words[0], primary_key)
            } else {
                0.0
            };
            if sc0 >= 0.78 {
                matched = true;
                norm_text = words[1..].join(" ");
            } else if words.len() >= 2 && words[1].len() >= 4 {
                let prefix_greet = matches!(words[0], "hey" | "ok" | "okay" | "hi" | "a" | "o" | "he");
                let sc1 = strsim::jaro_winkler(words[1], primary_key);
                let w2 = format!("{} {}", words[0], words[1]);
                let target2 = format!("hey {}", primary_key);
                let sc2 = strsim::jaro_winkler(&w2, &target2);
                if (prefix_greet && sc1 >= 0.78) || sc2 >= 0.80 {
                    matched = true;
                    norm_text = words[2..].join(" ");
                }
            }
        }
    }

    if !matched {
        return None;
    }

    // Strip repeated prefix/wake tokens if user echoed "hey nexus nexus open chrome".
    loop {
        let mut stripped = false;
        for &ww in prefixed.iter().chain(bare.iter()) {
            if norm_text == ww {
                norm_text.clear();
                stripped = true;
                break;
            }
            if let Some((start, end)) = find_word_phrase(&norm_text, ww) {
                if start == 0 {
                    norm_text = norm_text[end..].trim().to_string();
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }

    Some(norm_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_prefixed_and_start_wake_words_cleanly() {
        assert_eq!(extract_command("Hey Nexus open chrome", true, "nexus").as_deref(), Some("open chrome"));
        assert_eq!(extract_command("nexus", true, "nexus").as_deref(), Some(""));
        assert_eq!(extract_command("Hey Jarvis open Discord and next", true, "jarvis").as_deref(), Some("open discord and next"));
        assert_eq!(extract_command("Jarvish", true, "jarvis").as_deref(), Some(""));
        assert_eq!(extract_command("Hey Nova volume 40", true, "nova").as_deref(), Some("volume 40"));
        assert_eq!(extract_command("nova pause", true, "nova").as_deref(), Some("pause"));
    }

    #[test]
    fn rejects_casual_chatter_and_non_wake_phrases() {
        assert_eq!(extract_command("jai hok something happened", true, "jarvis"), None);
        assert_eq!(extract_command("windows service error", true, "jarvis"), None);
        assert_eq!(extract_command("the java compiler failed", true, "jarvis"), None);
        assert_eq!(extract_command("tell me about nexus phone", true, "nexus"), None);
        assert_eq!(extract_command("hey google pause", true, "nexus"), None);
        assert_eq!(extract_command("alexa volume up", true, "nova"), None);
    }

    #[test]
    fn url_encode_uses_percent_20_never_plus_for_spaces() {
        let encoded = url_encode("so pretty & chill");
        assert_eq!(encoded, "so%20pretty%20%26%20chill");
        assert!(!encoded.contains('+'));
    }

    #[test]
    fn strict_speaker_bleed_mode_requires_explicit_prefix() {
        assert_eq!(
            extract_command_with_mode("jarvis pause", true, "jarvis", true),
            None
        );
        assert_eq!(
            extract_command_with_mode("Hey Jarvis pause", true, "jarvis", true).as_deref(),
            Some("pause")
        );
    }
}
