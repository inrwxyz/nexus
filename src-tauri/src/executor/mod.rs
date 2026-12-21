//! Command normalization, intent parsing, and Windows/media execution pipeline.

mod browser_batch;
mod chain;
mod media_cmds;
mod parser;
mod window_cmds;

use std::collections::HashMap;

use crate::app_launcher::App;
use crate::vocab::Vocab;
use crate::voice;
use crate::window_mgr::is_app_open;

pub use chain::build_command_chain;
pub use parser::{is_timer_command, media_nav_intent, parse, Parsed};

/// Lazily caches YouTube / Spotify open checks so non-media commands skip OS window & process scans.
pub(crate) struct MediaOpenCache<F = fn(&str) -> bool>
where
    F: FnMut(&str) -> bool,
{
    checker: F,
    youtube: Option<bool>,
    spotify: Option<bool>,
}

impl MediaOpenCache<fn(&str) -> bool> {
    pub fn new() -> Self {
        Self::with_checker(is_app_open)
    }
}

impl<F> MediaOpenCache<F>
where
    F: FnMut(&str) -> bool,
{
    pub fn with_checker(checker: F) -> Self {
        Self {
            checker,
            youtube: None,
            spotify: None,
        }
    }

    pub fn youtube(&mut self) -> bool {
        if let Some(v) = self.youtube {
            return v;
        }
        let v = (self.checker)("youtube");
        self.youtube = Some(v);
        v
    }

    pub fn spotify(&mut self) -> bool {
        if let Some(v) = self.spotify {
            return v;
        }
        let v = (self.checker)("spotify");
        self.spotify = Some(v);
        v
    }
}

pub fn execute_single_command(
    raw_cmd: &str,
    vocab: &Vocab,
    apps: &mut [App],
    aliases: &mut HashMap<String, String>,
    voice_inst: Option<&voice::Voice>,
) -> bool {
    let line = raw_cmd.trim();
    if line.is_empty() {
        return false;
    }
    let lnorm = parser::normalize_command(line);

    if let Some(ok) = window_cmds::try_system_command(&lnorm) {
        return ok;
    }

    if let Some(ok) = crate::browser::try_handle_browser_command(&lnorm) {
        return ok;
    }

    if let Some(ok) = window_cmds::try_scroll_minimize_close(&lnorm) {
        return ok;
    }

    if let Some(ok) = media_cmds::try_video_pick(&lnorm, apps) {
        return ok;
    }

    if let Some(ok) = window_cmds::try_focus_window(&lnorm) {
        return ok;
    }

    let mut media_open = MediaOpenCache::new();

    if let Some(ok) = media_cmds::try_fullscreen_and_transport(&lnorm, &mut media_open) {
        return ok;
    }

    if let Some(ok) = media_cmds::try_search_and_play(&lnorm, apps, &mut media_open) {
        return ok;
    }

    window_cmds::try_app_and_vocab_command(line, &lnorm, vocab, apps, aliases, voice_inst)
}

pub fn execute_command(
    line: &str,
    vocab: &Vocab,
    apps: &mut [App],
    aliases: &mut HashMap<String, String>,
    voice_inst: Option<&voice::Voice>,
) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }

    let commands = build_command_chain(trimmed, apps);
    if commands.is_empty() {
        return false;
    }

    let mut any_ok = false;
    let mut i = 0usize;
    while i < commands.len() {
        if let Some(batch) = browser_batch::collect_browser_tab_batch(&commands, i) {
            println!(
                "🌐 Opening {} tab(s) in {} (single window)",
                batch.urls.len(),
                batch.service
            );
            if crate::browser::open_urls_with_profile(
                &batch.service,
                batch.profile.as_deref(),
                &batch.urls,
            ) {
                any_ok = true;
            }
            i += batch.consumed;
            continue;
        }
        if execute_single_command(&commands[i], vocab, apps, aliases, voice_inst) {
            any_ok = true;
        }
        i += 1;
    }
    any_ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn media_open_cache_queries_once_per_target_lazily() {
        let calls = RefCell::new(Vec::new());
        let mut cache = MediaOpenCache::with_checker(|name: &str| {
            calls.borrow_mut().push(name.to_string());
            name == "youtube"
        });
        assert!(calls.borrow().is_empty());
        assert!(cache.youtube());
        assert!(cache.youtube());
        assert!(!cache.spotify());
        assert_eq!(
            *calls.borrow(),
            vec!["youtube".to_string(), "spotify".to_string()]
        );
    }
}
