//! Media playback (WinRT GSMTC), YouTube/Spotify search & play, and video fullscreen controls.

use std::time::Duration;

use crate::app_launcher::{parse_full_search_intent, App, LAST_YOUTUBE_VIDEOS};
use crate::browser;
use crate::input::send_key;
use crate::media_native;
use crate::spotify::{is_sp_target, launch_spotify, open_spotify_app, sp_previous, SP_SESSION};
use crate::wake_word::{find_word_phrase, norm, strip_phrases, url_encode};
use crate::window_mgr::{close_app_by_name, list_windows};
use crate::youtube::{
    is_yt_target, open_youtube, open_youtube_app, play_youtube, search_youtube, yt_in_window,
    yt_pause_resume, yt_skip, YT_SESSION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

use super::parser::media_nav_intent;
use super::MediaOpenCache;

fn pick_youtube_result(apps: &[App], ordinal: usize, fallback_play: bool) -> bool {
    let pick_str = ordinal.to_string();
    if yt_in_window("pick", &pick_str) {
        return true;
    }
    if let Ok(lock) = LAST_YOUTUBE_VIDEOS.lock() {
        if let Some(video_id) = lock.get(ordinal - 1) {
            let url = format!("https://www.youtube.com/watch?v={video_id}");
            println!("▶️ Auto-playing #{} video in YouTube App: {url}", ordinal);
            open_youtube_app(apps, Some(&url));
            return true;
        }
    }
    if fallback_play {
        println!("▶️ Auto-playing YouTube playback via native media controls...");
        media_native::control_media(media_native::MediaAction::Play, Some(YT_SESSION));
    }
    true
}

fn starts_with_non_media_verb(lnorm: &str) -> bool {
    matches!(
        lnorm.split_whitespace().next(),
        Some(
            "open"
                | "launch"
                | "start"
                | "run"
                | "kholo"
                | "close"
                | "quit"
                | "exit"
                | "minimize"
                | "minimise"
                | "maximize"
                | "maximise"
                | "focus"
                | "switch"
                | "search"
                | "dhundo"
                | "khojo"
        )
    )
}

fn has_any_phrase(lnorm: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| find_word_phrase(lnorm, p).is_some())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TransportIntent {
    Previous,
    Next,
    Pause,
    Play,
}

fn match_video_pick_ordinal(lnorm: &str) -> Option<usize> {
    if starts_with_non_media_verb(lnorm)
        && !lnorm.contains("youtube")
        && !lnorm.contains("video")
        && !lnorm.contains("vedio")
    {
        return None;
    }

    const PICK_GROUPS: &[(usize, &[&str])] = &[
        (
            1,
            &[
                "first video",
                "number one video",
                "first one",
                "fast one",
                "play fast",
                "play first",
                "play fast one",
                "play first one",
                "first",
                "1st",
                "number one",
                "number 1",
                "1st video",
                "fast video",
                "number 1 video",
            ],
        ),
        (
            2,
            &[
                "second video",
                "number two video",
                "second one",
                "play second",
                "play second one",
                "second",
                "2nd",
                "number two",
                "number 2",
                "2nd video",
                "number 2 video",
            ],
        ),
        (
            3,
            &[
                "third video",
                "number three video",
                "third one",
                "play third",
                "play third one",
                "third",
                "3rd",
                "number three",
                "number 3",
                "3rd video",
                "number 3 video",
            ],
        ),
    ];

    PICK_GROUPS
        .iter()
        .find(|(_, phrases)| has_any_phrase(lnorm, phrases))
        .map(|(ord, _)| *ord)
}

/// Select the 1st, 2nd, or 3rd cached YouTube search result.
pub(crate) fn try_video_pick(lnorm: &str, apps: &[App]) -> Option<bool> {
    let ord = match_video_pick_ordinal(lnorm)?;
    Some(pick_youtube_result(apps, ord, ord == 1))
}

fn resolve_media_target(cmd: &str, media_open: &mut MediaOpenCache) -> Option<&'static str> {
    if cmd.contains("youtube") || cmd.contains("video") {
        return Some(YT_SESSION);
    }
    if cmd.contains("spotify")
        || cmd.contains("song")
        || cmd.contains("gana")
        || cmd.contains("gaan")
    {
        return Some(SP_SESSION);
    }

    let yt_playing = media_native::is_playing(Some(YT_SESSION));
    let sp_playing = media_native::is_playing(Some(SP_SESSION));
    if yt_playing && !sp_playing {
        Some(YT_SESSION)
    } else if sp_playing && !yt_playing {
        Some(SP_SESSION)
    } else {
        let youtube_open = media_open.youtube();
        let spotify_open = media_open.spotify();
        if youtube_open && !spotify_open {
            Some(YT_SESSION)
        } else if spotify_open && !youtube_open {
            Some(SP_SESSION)
        } else {
            None
        }
    }
}

/// Handle video fullscreen enter/exit and WinRT GSMTC transport actions (prev/next/pause/play).
pub(crate) fn try_fullscreen_and_transport(
    lnorm: &str,
    media_open: &mut MediaOpenCache,
) -> Option<bool> {
    let is_fullscreen_video = (lnorm.contains("full screen")
        || lnorm.contains("fullscreen")
        || lnorm.contains("full scren"))
        && (lnorm.contains("youtube")
            || lnorm.contains("video")
            || lnorm.contains("vedio")
            || lnorm == "full screen"
            || lnorm == "fullscreen");

    let is_exit_fullscreen = lnorm.contains("exit full screen")
        || lnorm.contains("exit fullscreen")
        || lnorm.contains("normal screen")
        || lnorm.contains("choto koro")
        || lnorm.contains("close fullscreen");

    if is_fullscreen_video && !lnorm.contains("maximize") {
        println!("🖥️ Fullscreen Video: Toggling YouTube / Video Fullscreen ('F')...");
        let wins = list_windows();
        if let Some(w) = wins
            .iter()
            .find(|w| norm(&w.title).contains("youtube") || norm(&w.exe).contains("youtube"))
        {
            unsafe {
                ShowWindow(w.hwnd, if IsIconic(w.hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
                SetForegroundWindow(w.hwnd);
            }
            std::thread::sleep(Duration::from_millis(80));
            send_key(0x46);
            println!("✅ YouTube video fullscreen toggled ('F')");
        } else {
            send_key(0x46);
            println!("✅ Fullscreen key ('F') sent to active window");
        }
        return Some(true);
    }

    if is_exit_fullscreen {
        println!("🖥️ Fullscreen Video: Exiting Fullscreen (Escape)...");
        let wins = list_windows();
        if let Some(w) = wins
            .iter()
            .find(|w| norm(&w.title).contains("youtube") || norm(&w.exe).contains("youtube"))
        {
            unsafe {
                SetForegroundWindow(w.hwnd);
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        send_key(VK_ESCAPE as u8);
        return Some(true);
    }

    dispatch_transport(lnorm, media_open)
}

fn classify_transport_intent(lnorm: &str) -> Option<TransportIntent> {
    if starts_with_non_media_verb(lnorm) {
        return None;
    }

    if media_nav_intent(lnorm) == Some(false)
        || has_any_phrase(
            lnorm,
            &[
                "previous",
                "prev track",
                "pichla",
                "prevuse",
                "play previous",
                "prev video",
                "prev song",
                "last song",
                "last track",
            ],
        )
    {
        return Some(TransportIntent::Previous);
    }

    if media_nav_intent(lnorm) == Some(true)
        || has_any_phrase(
            lnorm,
            &[
                "next song",
                "next track",
                "next",
                "play next",
                "next video",
                "skip",
                "change the song",
                "change song",
                "agla gana",
                "agla video",
            ],
        )
    {
        return Some(TransportIntent::Next);
    }

    if has_any_phrase(
        lnorm,
        &["pause", "stop music", "stop", "band karo", "ruk jao", "puse"],
    ) {
        return Some(TransportIntent::Pause);
    }

    if has_any_phrase(lnorm, &["resume", "unpause"]) || lnorm == "play" || lnorm == "continue" {
        return Some(TransportIntent::Play);
    }

    None
}

fn dispatch_transport(lnorm: &str, media_open: &mut MediaOpenCache) -> Option<bool> {
    let intent = classify_transport_intent(lnorm)?;
    let target = resolve_media_target(lnorm, media_open);
    match intent {
        TransportIntent::Previous => {
            println!("⏮️ Media: Previous on {:?}", target.unwrap_or("active session"));
            if is_yt_target(target) {
                yt_skip(false);
            } else if is_sp_target(target) {
                sp_previous();
            } else {
                media_native::control_media(media_native::MediaAction::Previous, target);
            }
        }
        TransportIntent::Next => {
            println!("⏭️ Media: Next on {:?}", target.unwrap_or("active session"));
            if is_yt_target(target) {
                yt_skip(true);
            } else {
                media_native::control_media(media_native::MediaAction::Next, target);
            }
        }
        TransportIntent::Pause => {
            println!("⏸️ Media: Pausing {:?}", target.unwrap_or("active session"));
            if is_yt_target(target) {
                yt_pause_resume(true);
            } else {
                media_native::control_media(media_native::MediaAction::Pause, target);
            }
        }
        TransportIntent::Play => {
            println!("▶️ Media: Resuming {:?}", target.unwrap_or("active session"));
            if is_yt_target(target) {
                yt_pause_resume(false);
            } else {
                media_native::control_media(media_native::MediaAction::Play, target);
            }
        }
    }
    Some(true)
}

/// Handle web/YouTube/Spotify search, compound open+play, play song requests, and quick YouTube/Spotify launch/close.
pub(crate) fn try_search_and_play(
    lnorm: &str,
    apps: &[App],
    media_open: &mut MediaOpenCache,
) -> Option<bool> {
    if let Some(intent) = parse_full_search_intent(lnorm) {
        let service = intent.service.as_str();
        let query = intent.query.as_str();
        let prof = intent.profile.as_deref();
        let is_browser_target = !matches!(service, "spotify" | "youtube");
        if query.is_empty() {
            println!("🔍 Opening {}...", service);
            if service == "spotify" {
                launch_spotify(None);
            } else if is_browser_target {
                browser::open_url_with_profile(service, prof, "https://www.google.com/");
            } else {
                open_youtube(apps);
            }
            return Some(true);
        }

        match service {
            "spotify" => launch_spotify(Some(query)),
            "youtube" => search_youtube(apps, query),
            _ => {
                let url = format!("https://www.google.com/search?q={}", url_encode(query));
                if let Some(p) = prof {
                    println!("🌐 Searching in {} (profile {}): {}", service, p, query);
                } else {
                    println!("🌐 Searching in {}: {}", service, query);
                }
                browser::open_url_with_profile(service, prof, &url);
            }
        }
        return Some(true);
    }

    if (lnorm.contains("open") || lnorm.contains("kholo"))
        && (lnorm.contains("play")
            || lnorm.contains("song")
            || lnorm.contains("gana")
            || lnorm.contains("chalao")
            || lnorm.contains("chala")
            || lnorm.contains("bajao"))
    {
        let is_yt = lnorm.contains("youtube");
        let is_sp = lnorm.contains("spotify");
        if is_yt || is_sp {
            let clean = strip_phrases(
                lnorm,
                &[
                    "open", "kholo", "and", "aur", "ar", "please", "on youtube", "in youtube",
                    "youtube mein", "youtube me", "youtube par", "youtube", "on spotify",
                    "in spotify", "spotify mein", "spotify me", "spotify par", "spotify", "play",
                    "the song", "song", "gana", "a song", "chalao", "chala", "bajao", "karo",
                    "koro",
                ],
            );
            let clean_q = clean.split_whitespace().collect::<Vec<_>>().join(" ");
            let q_opt = if clean_q.is_empty() || clean_q == "music" || clean_q == "something" {
                None
            } else {
                Some(clean_q.as_str())
            };
            if is_yt {
                play_youtube(apps, q_opt);
            } else {
                launch_spotify(q_opt);
            }
            return Some(true);
        }
    }

    let is_play = (lnorm.starts_with("play")
        || lnorm.starts_with("song ")
        || lnorm.starts_with("gana ")
        || lnorm.ends_with(" play")
        || lnorm.contains("chalao")
        || lnorm.contains("chala")
        || lnorm.contains("bajao"))
        && lnorm != "play next";

    if is_play {
        let youtube_explicit = lnorm.contains("youtube");
        let spotify_explicit = lnorm.contains("spotify");
        let use_youtube =
            youtube_explicit || (!spotify_explicit && media_open.youtube() && !media_open.spotify());

        let clean = strip_phrases(
            lnorm,
            &[
                "play", "the song", "song", "gana", "a song", "ei gaan ta", "ei gan ta",
                "ei gaan", "ei gan", "gaan ta", "gan ta", "gaan", "on youtube", "in youtube",
                "youtube mein", "youtube me", "youtube par", "youtube", "on spotify", "in spotify",
                "spotify mein", "spotify me", "spotify par", "spotify", "karo", "koro", "kardo",
                "chalao", "chala", "bajao", "please", "dekhao", "ei", "ta", "eta", "ota",
            ],
        );
        let clean_query = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        let query_opt = if clean_query.is_empty()
            || clean_query == "music"
            || clean_query == "something"
            || clean_query == "on"
        {
            None
        } else {
            Some(clean_query.as_str())
        };

        if use_youtube {
            play_youtube(apps, query_opt);
        } else {
            launch_spotify(query_opt);
        }
        return Some(true);
    }

    if (lnorm.contains("open") || lnorm.contains("kholo")) && lnorm.contains("youtube") {
        open_youtube(apps);
        return Some(true);
    }

    if (lnorm.contains("open") || lnorm.contains("kholo")) && lnorm.contains("spotify") {
        open_spotify_app();
        return Some(true);
    }

    let close_verb = lnorm.contains("close")
        || lnorm.contains("band")
        || lnorm.contains("cut")
        || lnorm.contains("kete");

    if close_verb && lnorm.contains("youtube") {
        close_app_by_name("youtube");
        return Some(true);
    }

    if close_verb && lnorm.contains("spotify") {
        close_app_by_name("spotify");
        return Some(true);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_media_verbs_never_hijack_transport_or_video_pick() {
        assert_eq!(classify_transport_intent("open previous app"), None);
        assert_eq!(classify_transport_intent("search previous match"), None);
        assert_eq!(classify_transport_intent("open preview"), None);
        assert_eq!(classify_transport_intent("open skippy"), None);
        assert_eq!(classify_transport_intent("previous track"), Some(TransportIntent::Previous));
        assert_eq!(classify_transport_intent("previous"), Some(TransportIntent::Previous));
        assert_eq!(classify_transport_intent("next song"), Some(TransportIntent::Next));
        assert_eq!(classify_transport_intent("pause"), Some(TransportIntent::Pause));

        assert_eq!(match_video_pick_ordinal("open fast food"), None);
        assert_eq!(match_video_pick_ordinal("search second monitor"), None);
        assert_eq!(match_video_pick_ordinal("play first video"), Some(1));
        assert_eq!(match_video_pick_ordinal("second one"), Some(2));
    }
}
