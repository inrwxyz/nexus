//! Multi-command voice chain splitter and verb inheritance.

use crate::app_launcher::App;
use crate::wake_word::{find_word_phrase, norm};

use super::parser::normalize_command;

const OBJECT_VERBS: &[(&str, &str)] = &[
    ("open", "open"),
    ("launch", "open"),
    ("start", "open"),
    ("run", "open"),
    ("kholo", "open"),
    ("close", "close"),
    ("quit", "close"),
    ("exit", "close"),
    ("band karo", "close"),
    ("bondho koro", "close"),
    ("kete dao", "close"),
    ("cut karo", "close"),
    ("kato", "close"),
    ("minimize", "minimize"),
    ("minimise", "minimize"),
    ("shrink", "minimize"),
    ("choto koro", "minimize"),
    ("maximize", "maximize"),
    ("maximise", "maximize"),
    ("enlarge", "maximize"),
    ("focus", "focus"),
    ("switch to", "focus"),
    ("show", "focus"),
    ("bring up", "focus"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum MediaCtx {
    YouTube,
    Spotify,
}

/// Joins duration `"X hours and Y minutes"` before splitting so timer phrases stay whole.
fn protect_compound_and(lnorm: &str, apps: &[App]) -> String {
    let mut out = lnorm.to_string();

    // Protect installed multi-word app names that contain `" and "` (e.g. "Mount and Blade").
    for a in apps {
        let an = norm(&a.name);
        if an.contains(" and ") {
            let escaped = an.replace(" and ", " __and__ ");
            out = out.replace(&an, &escaped);
        }
    }

    // Protect `"hour(s)/minute(s) and ..."` duration compounds inside timer/shutdown triggers.
    let words: Vec<&str> = out.split_whitespace().collect();
    let mut fixed: Vec<String> = Vec::with_capacity(words.len());
    for i in 0..words.len() {
        let w = words[i];
        if w == "and" && i > 0 && i + 1 < words.len() {
            let prev = words[i - 1];
            let next = words[i + 1];
            let prev_is_time = matches!(
                prev,
                "hour" | "hours" | "hr" | "hrs" | "minute" | "minutes" | "min" | "mins" | "ghanta"
            );
            let next_is_num_or_unit = next.chars().any(|c| c.is_ascii_digit())
                || matches!(
                    next,
                    "a" | "half"
                        | "one"
                        | "two"
                        | "three"
                        | "four"
                        | "five"
                        | "ten"
                        | "fifteen"
                        | "twenty"
                        | "thirty"
                        | "forty"
                        | "fifty"
                );
            if prev_is_time && next_is_num_or_unit {
                fixed.push("__and__".to_string());
                continue;
            }
        }
        fixed.push(w.to_string());
    }
    fixed.join(" ")
}

fn split_punctuation_clauses(raw: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = raw.as_bytes();
    let mut start = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        let is_semi = b == b';';
        let is_list_comma = b == b','
            && !(idx > 0
                && idx + 1 < bytes.len()
                && bytes[idx - 1].is_ascii_digit()
                && bytes[idx + 1].is_ascii_digit());
        if is_semi || is_list_comma {
            let slice = raw[start..idx].trim();
            if !slice.is_empty() {
                parts.push(slice);
            }
            start = idx + 1;
        }
    }
    let tail = raw[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn flush_clause(cur: &mut Vec<String>, out: &mut Vec<String>) {
    if !cur.is_empty() {
        out.push(cur.join(" ").replace("__and__", "and"));
        cur.clear();
    }
}

fn split_raw_clauses(raw: &str, apps: &[App]) -> Vec<String> {
    let mut raw_clauses: Vec<String> = Vec::new();

    for segment in split_punctuation_clauses(raw) {
        let mut norm_line = normalize_command(segment);
        norm_line = protect_compound_and(&norm_line, apps);

        let tokens: Vec<&str> = norm_line.split_whitespace().collect();
        let mut cur: Vec<String> = Vec::new();
        let mut i = 0usize;

        while i < tokens.len() {
            let t = tokens[i];
            let two_word_conn = i + 1 < tokens.len()
                && matches!(
                    (t, tokens[i + 1]),
                    ("and", "then") | ("and", "also") | ("aur", "fir") | ("ar", "tarpor")
                );
            if two_word_conn {
                flush_clause(&mut cur, &mut raw_clauses);
                i += 2;
                continue;
            }

            let single_conn = matches!(t, "and" | "then" | "tarpor" | "erpor" | "aur" | "ar");
            if single_conn {
                // Keep `"search X and Y"` or `"play <song title> and <more title>"` unbroken unless
                // the right side begins with an explicit new command verb/action.
                let in_search = cur
                    .iter()
                    .any(|w| matches!(w.as_str(), "search" | "dhundo" | "khojo"));
                let in_play = cur.first().map(String::as_str) == Some("play");
                let rhs_starts_explicit = i + 1 < tokens.len()
                    && (starts_with_object_verb(&tokens[i + 1..].join(" ")).is_some()
                        || is_standalone_action(&tokens[i + 1..].join(" ")));

                if (in_search || in_play) && !rhs_starts_explicit {
                    cur.push(t.to_string());
                    i += 1;
                    continue;
                }

                flush_clause(&mut cur, &mut raw_clauses);
                i += 1;
                continue;
            }

            cur.push(t.to_string());
            i += 1;
        }

        flush_clause(&mut cur, &mut raw_clauses);
    }

    // Merge consecutive `"open youtube"` + `"play ..."` (or `"open spotify"` + `"play ..."`) so the
    // dedicated launch+play path opens a single player window/tab instead of two.
    let mut merged: Vec<String> = Vec::with_capacity(raw_clauses.len());
    for clause in raw_clauses {
        if let Some(prev) = merged.last_mut() {
            let prev_is_yt_open = *prev == "open youtube" || *prev == "youtube kholo";
            let prev_is_sp_open = *prev == "open spotify" || *prev == "spotify kholo";
            let next_is_play = clause == "play"
                || clause.starts_with("play ")
                || clause.starts_with("song ")
                || clause.starts_with("gana ");
            if (prev_is_yt_open && next_is_play && !clause.contains("spotify"))
                || (prev_is_sp_open && next_is_play && !clause.contains("youtube"))
            {
                *prev = format!("{prev} and {clause}");
                continue;
            }
        }
        merged.push(clause);
    }

    merged
}

fn starts_with_object_verb(s: &str) -> Option<&'static str> {
    let trimmed = s.trim();
    for &(phrase, canonical) in OBJECT_VERBS {
        if trimmed == phrase || trimmed.starts_with(&format!("{phrase} ")) {
            return Some(canonical);
        }
    }
    None
}

fn is_standalone_action(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return false;
    }
    const PREFIXES: &[&str] = &[
        "next",
        "skip",
        "previous",
        "prev",
        "last song",
        "last track",
        "pause",
        "resume",
        "unpause",
        "play",
        "continue",
        "stop",
        "mute",
        "unmute",
        "volume",
        "sound",
        "awaaz",
        "brightness",
        "set brightness",
        "scroll",
        "page up",
        "page down",
        "search",
        "dhundo",
        "khojo",
        "timer",
        "set timer",
        "set a timer",
        "set the timer",
        "start timer",
        "lock",
        "shutdown",
        "shut down",
        "restart",
        "reboot",
        "cancel shutdown",
        "abort shutdown",
        "stop shutdown",
        "sleep",
        "screenshot",
        "snip",
        "take screenshot",
        "circle",
        "fullscreen",
        "full screen",
        "exit fullscreen",
        "exit full screen",
        "normal screen",
        "show desktop",
        "minimize all",
        "first",
        "fast",
        "1st",
        "second",
        "2nd",
        "third",
        "3rd",
        "apps",
        "windows",
        "in this browser",
        "on youtube",
        "on spotify",
    ];
    PREFIXES
        .iter()
        .any(|p| trimmed == *p || trimmed.starts_with(&format!("{p} ")))
        || find_word_phrase(trimmed, "volume").is_some()
        || find_word_phrase(trimmed, "brightness").is_some()
        || find_word_phrase(trimmed, "timer").is_some()
        || find_word_phrase(trimmed, "scroll").is_some()
}

/// Expands a multi-command sentence into normalized, ordered single commands with verb inheritance
/// (e.g. `"open Claude and Spotify and Antigravity"` -> `["open claude", "open spotify", "open antigravity"]`).
pub fn build_command_chain(raw_cmd: &str, apps: &[App]) -> Vec<String> {
    let clauses = split_raw_clauses(raw_cmd, apps);
    let mut result: Vec<String> = Vec::with_capacity(clauses.len());
    let mut inherited_verb: Option<&'static str> = None;
    let mut media_ctx: Option<MediaCtx> = None;

    for clause in clauses {
        let mut c = clause.trim().to_string();
        if c.is_empty() {
            continue;
        }

        if let Some(v) = starts_with_object_verb(&c) {
            inherited_verb = Some(v);
            if c.contains("youtube") {
                media_ctx = Some(MediaCtx::YouTube);
            } else if c.contains("spotify") {
                media_ctx = Some(MediaCtx::Spotify);
            }
            result.push(c);
            continue;
        }

        if is_standalone_action(&c) {
            inherited_verb = None;
            if (c == "play" || c.starts_with("play "))
                && !c.contains("youtube")
                && !c.contains("spotify")
                && c != "play next"
            {
                if let Some(ctx) = media_ctx {
                    c = match ctx {
                        MediaCtx::YouTube => format!("{c} on youtube"),
                        MediaCtx::Spotify => format!("{c} on spotify"),
                    };
                }
            }
            if c.contains("youtube") {
                media_ctx = Some(MediaCtx::YouTube);
            } else if c.contains("spotify") {
                media_ctx = Some(MediaCtx::Spotify);
            }
            result.push(c);
            continue;
        }

        // Bare noun / app target (e.g. "spotify", "antigravity" after "open claude"):
        // inherit the active object verb so `"close Discord and Chrome"` closes both cleanly.
        if let Some(v) = inherited_verb {
            let trimmed_filler = c
                .trim_start_matches("also ")
                .trim_start_matches("please ")
                .trim_start_matches("now ")
                .trim();
            let target = if trimmed_filler.is_empty() {
                c.as_str()
            } else {
                trimmed_filler
            };
            c = format!("{v} {target}");
        }
        if c.contains("youtube") {
            media_ctx = Some(MediaCtx::YouTube);
        } else if c.contains("spotify") {
            media_ctx = Some(MediaCtx::Spotify);
        }
        result.push(c);
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_apps() -> Vec<App> {
        vec![
            App {
                name: "Claude".to_string(),
                id: "claude.exe".to_string(),
            },
            App {
                name: "Spotify".to_string(),
                id: "spotify.exe".to_string(),
            },
            App {
                name: "Antigravity".to_string(),
                id: "antigravity.exe".to_string(),
            },
            App {
                name: "Mount and Blade".to_string(),
                id: "mb.exe".to_string(),
            },
        ]
    }

    #[test]
    fn inherits_open_and_close_verbs_across_arbitrary_lists() {
        let apps = fake_apps();
        assert_eq!(
            build_command_chain("open Claude and Spotify and Antigravity and Discord", &apps),
            vec![
                "open claude",
                "open spotify",
                "open antigravity",
                "open discord",
            ]
        );
        assert_eq!(
            build_command_chain("close Discord, Chrome and Spotify", &apps),
            vec!["close discord", "close chrome", "close spotify"]
        );
    }

    #[test]
    fn handles_mixed_chains_and_keeps_standalone_actions_separate() {
        let apps = fake_apps();
        assert_eq!(
            build_command_chain("open Discord and next and volume 50 and brightness 80", &apps),
            vec!["open discord", "next", "volume 50", "brightness 80"]
        );
    }

    #[test]
    fn preserves_youtube_open_play_search_and_app_names_with_and() {
        let apps = fake_apps();
        assert_eq!(
            build_command_chain("open YouTube and play song", &apps),
            vec!["open youtube and play song"]
        );
        assert_eq!(
            build_command_chain("open Mount and Blade and Spotify", &apps),
            vec!["open mount and blade", "open spotify"]
        );
        assert_eq!(
            build_command_chain("search tom and jerry on youtube", &apps),
            vec!["search tom and jerry on youtube"]
        );
        assert_eq!(
            build_command_chain("open chrome and set timer 1 hour and 30 minutes", &apps),
            vec!["open chrome", "set timer 1 hour and 30 minutes"]
        );
    }
}
