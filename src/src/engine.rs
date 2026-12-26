use std::sync::{atomic::Ordering, Arc, Condvar, Mutex};
use std::time::Duration;

static VOICE_WAKE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

/// Wakes the voice engine immediately when module state or boot unlock changes.
pub fn wake_voice_engine() {
    let _g = VOICE_WAKE.0.lock().unwrap();
    VOICE_WAKE.1.notify_all();
}

use crate::app_launcher::scan_apps;
use crate::events;
use crate::executor::execute_command;
use crate::island_bridge;
use crate::pill;
use crate::settings;
use crate::sound;
use crate::vocab::{load_aliases, load_vocab};
use crate::voice;
use crate::wake_word::extract_command_with_mode;
use crate::MIC_MUTED;

#[allow(clippy::too_many_arguments)]
fn dispatch_heard_command(
    raw_cmd: &str,
    alternatives: &[String],
    vocab: &crate::vocab::Vocab,
    apps: &mut [crate::app_launcher::App],
    aliases: &mut std::collections::HashMap<String, String>,
    v: &voice::Voice,
    pill: &Arc<pill::CornerPill>,
    use_pill: bool,
    use_island: bool,
) {
    let mut matched_cmd = raw_cmd;
    let mut ok = execute_command(raw_cmd, vocab, apps, aliases, Some(v));

    if !ok {
        for alt in alternatives {
            let trimmed = alt.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(raw_cmd) {
                continue;
            }
            if execute_command(trimmed, vocab, apps, aliases, Some(v)) {
                matched_cmd = trimmed;
                ok = true;
                break;
            }
        }
    }

    if use_island {
        island_bridge::notify_done(ok);
    } else if use_pill {
        pill.show_action(matched_cmd, ok);
    }

    events::emit_voice(
        "action",
        if ok {
            format!("Action: \"{}\" (Success)", matched_cmd)
        } else {
            format!("Action: \"{}\" (Failed)", matched_cmd)
        },
        if ok { "Completed" } else { "Unknown" },
    );
}

pub fn start_voice_engine(settings_state: Arc<Mutex<settings::AuraSettings>>) {
    let vocab = load_vocab();
    let mut aliases = load_aliases();
    let mut apps = scan_apps();
    let require_wake_word = true;

    loop {
        // When Voice is turned OFF (or inactive during --silent PC boot), keep zero mic handles,
        // zero CornerPill windows/threads, and zero idle wakeups via Condvar.
        while !settings_state.lock().unwrap().module_should_run_now("voice") {
            voice::set_listening_allowed(false);
            events::set_mic_level(0.0);
            let g = VOICE_WAKE.0.lock().unwrap();
            let _ = VOICE_WAKE.1.wait_timeout(g, Duration::from_secs(15));
        }
        voice::set_listening_allowed(true);

        let pill = std::sync::Arc::new(pill::CornerPill::new());
        pill::spawn_pill_window(pill.shared.clone());

        let mut v = match voice::Voice::new() {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Failed to initialize voice: {e}");
                pill.destroy();
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        };

        v.calibrate();

        loop {
            if !settings_state.lock().unwrap().module_should_run_now("voice") {
                break;
            }

            if MIC_MUTED.load(Ordering::Relaxed) {
                events::set_mic_level(0.0);
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }

            match v.wait_for_wake_word() {
                Ok(Some(heard)) => {
                    let raw = heard.text.trim();

                    if raw.is_empty() {
                        continue;
                    }

                    let (current_wake, anim_on, sys_island_on, island_on) = {
                        let s = settings_state.lock().unwrap();
                        (
                            s.wake_word.clone(),
                            s.voice_animations,
                            s.island_animations,
                            s.show_on_island,
                        )
                    };

                    let matched_cmd = std::iter::once(raw)
                        .chain(heard.alternatives.iter().map(|s| s.trim()))
                        .filter(|s| !s.is_empty())
                        .find_map(|cand| {
                            extract_command_with_mode(
                                cand,
                                require_wake_word,
                                &current_wake,
                                heard.speaker_bleed_active,
                            )
                        });

                    if let Some(cmd) = matched_cmd {
                        // Zero runtime polling: routing follows the user's saved toggle directly.
                        let use_island = anim_on && sys_island_on && island_on;
                        let use_pill = anim_on && !use_island;

                        if cmd.is_empty() {
                            sound::play_wake_chime();

                            if use_island {
                                island_bridge::notify_wake();
                                pill.hide();
                            } else if use_pill {
                                pill.show_listening();
                            } else {
                                pill.hide();
                            }

                            events::emit_voice("wake", "Listening for your command...", "Listening");

                            v.reset_buffers();

                            let next_heard_res = if use_island {
                                v.wait_for_command_with_level(island_bridge::notify_level)
                            } else {
                                v.wait_for_command()
                            };

                            if let Ok(Some(next_heard)) = next_heard_res {
                                let next_cmd = next_heard.text.trim();

                                if !next_cmd.is_empty() {
                                    if use_island {
                                        island_bridge::notify_thinking(None);
                                    } else if use_pill {
                                        pill.show_speech(next_cmd);
                                    }

                                    events::emit_voice(
                                        "speech",
                                        format!("Heard: \"{}\"", next_cmd),
                                        "Processing",
                                    );

                                    dispatch_heard_command(
                                        next_cmd,
                                        &next_heard.alternatives,
                                        &vocab,
                                        &mut apps,
                                        &mut aliases,
                                        &v,
                                        &pill,
                                        use_pill,
                                        use_island,
                                    );
                                } else {
                                    if use_island {
                                        island_bridge::notify_cancel();
                                    } else if use_pill {
                                        pill.hide();
                                    }
                                }
                            } else {
                                if use_island {
                                    island_bridge::notify_cancel();
                                } else if use_pill {
                                    pill.hide();
                                }
                            }
                        } else {
                            sound::play_wake_chime();

                            if use_island {
                                island_bridge::notify_thinking(None);
                                pill.hide();
                            } else if use_pill {
                                pill.show_speech(&cmd);
                            } else {
                                pill.hide();
                            }

                            events::emit_voice(
                                "speech",
                                format!("Heard: \"{}\"", cmd),
                                "Processing",
                            );

                            dispatch_heard_command(
                                &cmd,
                                &[],
                                &vocab,
                                &mut apps,
                                &mut aliases,
                                &v,
                                &pill,
                                use_pill,
                                use_island,
                            );
                        }
                    }
                }

                Ok(None) => {}

                Err(e) => {
                    eprintln!("Voice error: {e}");
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }

        // Shutdown Voice resources completely when turned OFF: close mic stream + destroy pill HWND + trim RAM.
        voice::set_listening_allowed(false);
        events::set_mic_level(0.0);
        pill.destroy();
        drop(v);
        unsafe {
            let _ = windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet(
                windows_sys::Win32::System::Threading::GetCurrentProcess(),
            );
        }
    }
}