//! Shared text normalization, fuzzy matching, phrase scanning, URL encoding, and CLI prompt helpers.

use std::io::{self, BufRead, Write};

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

/// Similarity score in 0.0..=1.0 between query text and a candidate app/window name.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_uses_percent_20_never_plus_for_spaces() {
        let encoded = url_encode("so pretty & chill");
        assert_eq!(encoded, "so%20pretty%20%26%20chill");
        assert!(!encoded.contains('+'));
    }
}
