//! Static voice command reference groups shown in the Commands tab.

pub struct CommandGroup {
    pub title: &'static str,
    pub rows: &'static [(&'static str, &'static str, &'static str)],
}

pub const COMMAND_GROUPS: &[CommandGroup] = &[
    CommandGroup {
        title: "Apps & Windows",
        rows: &[
            (
                "Open or launch apps",
                "\"open Chrome\" · \"VS Code kholo\"",
                "launch",
            ),
            (
                "Close running apps",
                "\"close Discord\" · \"Spotify bondho koro\"",
                "close",
            ),
            (
                "Minimize, maximize, focus & scroll",
                "\"minimize Discord\" · \"switch to Code\" · \"scroll down\"",
                "window",
            ),
        ],
    },
    CommandGroup {
        title: "Media, YouTube & Spotify",
        rows: &[
            (
                "Playback transport",
                "\"play music\" · \"pause\" · \"next song\" · \"previous track\"",
                "SMTC",
            ),
            (
                "Search & play tracks or videos",
                "\"play lo-fi on YouTube\" · \"play Starboy on Spotify\"",
                "media",
            ),
            (
                "Pick search results & fullscreen",
                "\"play first video\" · \"second one\" · \"fullscreen\"",
                "video",
            ),
        ],
    },
    CommandGroup {
        title: "Web & Browser Search",
        rows: &[
            (
                "Search Google or a browser",
                "\"search weather in Dhaka\" · \"in this browser search Rust\"",
                "browser",
            ),
        ],
    },
    CommandGroup {
        title: "Volume, Per-App Audio & Brightness",
        rows: &[
            (
                "Master volume & mute",
                "\"volume up\" · \"volume 40%\" · \"mute\"",
                "audio",
            ),
            (
                "Per-app audio control",
                "\"Chrome volume 30\" · \"Spotify mute\"",
                "session",
            ),
            (
                "Display brightness",
                "\"brightness up\" · \"set brightness 50\"",
                "display",
            ),
        ],
    },
    CommandGroup {
        title: "Timers on Inex Island",
        rows: &[
            (
                "Start countdown timers",
                "\"timer 10 minutes\" · \"timer 30s\" · \"timer 1 hour\"",
                "Island",
            ),
        ],
    },
    CommandGroup {
        title: "Screenshot & Circle to Search",
        rows: &[
            (
                "Instant screenshot & snip",
                "\"take screenshot\" · \"snip screenshot\"",
                "capture",
            ),
            (
                "Circle to Search overlay",
                "\"circle to search\" · \"circle to search off\"",
                "OCR",
            ),
        ],
    },
    CommandGroup {
        title: "PC Power & Quick System",
        rows: &[
            (
                "Lock, sleep & desktop",
                "\"lock pc\" · \"sleep computer\" · \"show desktop\"",
                "power",
            ),
            (
                "Scheduled shutdown / cancel",
                "\"shutdown in 10 minutes\" · \"restart in 5m\" · \"cancel shutdown\"",
                "timer",
            ),
        ],
    },
];

pub const TARGET_LANGS: &[(&str, &str)] = &[
    ("bn", "Bengali"),
    ("en", "English"),
    ("hi", "Hindi"),
    ("es", "Spanish"),
    ("ja", "Japanese"),
    ("fr", "French"),
    ("de", "German"),
    ("ar", "Arabic"),
    ("ko", "Korean"),
    ("zh-CN", "Chinese"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
];

pub fn lang_label(code: &str) -> &'static str {
    TARGET_LANGS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| *n)
        .unwrap_or("Bengali")
}
