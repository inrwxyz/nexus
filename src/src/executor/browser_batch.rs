//! Fuses consecutive browser open / `new tab` / search clauses into a single multi-tab
//! browser launch so commands like `"open chrome and search amazon and open new tab and search wikipedia"`
//! open one browser window with multiple tabs instead of racing into duplicate windows.

use crate::app_launcher::parse_full_search_intent;
use crate::browser;
use crate::text_util::{norm, url_encode};

pub(crate) struct BrowserTabBatch {
    pub service: String,
    pub profile: Option<String>,
    pub urls: Vec<String>,
    pub consumed: usize,
}

fn is_new_tab_clause(cmd: &str) -> bool {
    matches!(
        norm(cmd).as_str(),
        "new tab" | "open new tab" | "open a new tab"
    )
}

fn is_browser_search_service(service: &str) -> bool {
    !matches!(service, "spotify" | "youtube")
}

/// Checks if `commands[start..]` forms a multi-command browser tab batch (`consumed >= 2` and `urls >= 1`).
pub(crate) fn collect_browser_tab_batch(commands: &[String], start: usize) -> Option<BrowserTabBatch> {
    let first = commands.get(start)?;
    let first_intent = parse_full_search_intent(first)?;
    if !is_browser_search_service(&first_intent.service) {
        return None;
    }
    // Only batch when the first clause explicitly names a browser (e.g. "open chrome and search X").
    browser::parse_browser_mention(&norm(first))?;

    let service = first_intent.service;
    let profile = first_intent.profile;
    let mut urls = Vec::new();
    let mut consumed = 1usize;

    if !first_intent.query.is_empty() {
        urls.push(format!(
            "https://www.google.com/search?q={}",
            url_encode(&first_intent.query)
        ));
    }

    let mut i = start + 1;
    while i < commands.len() {
        let cur = &commands[i];
        if is_new_tab_clause(cur) {
            if let Some(next) = commands.get(i + 1) {
                if let Some(next_intent) = parse_full_search_intent(next) {
                    if is_browser_search_service(&next_intent.service)
                        && (next_intent.service == service || next_intent.service == "google")
                        && next_intent.profile == profile
                    {
                        if !next_intent.query.is_empty() {
                            urls.push(format!(
                                "https://www.google.com/search?q={}",
                                url_encode(&next_intent.query)
                            ));
                        }
                        consumed += 2;
                        i += 2;
                        continue;
                    }
                }
            }
            break;
        }

        if let Some(intent) = parse_full_search_intent(cur) {
            if is_browser_search_service(&intent.service)
                && intent.service == service
                && intent.profile == profile
                && !intent.query.is_empty()
            {
                urls.push(format!(
                    "https://www.google.com/search?q={}",
                    url_encode(&intent.query)
                ));
                consumed += 1;
                i += 1;
                continue;
            }
        }
        break;
    }

    if consumed >= 2 && !urls.is_empty() {
        Some(BrowserTabBatch {
            service,
            profile,
            urls,
            consumed,
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_open_chrome_multi_tab_searches_into_one_launch() {
        let cmds = vec![
            "open chrome and search amazon".to_string(),
            "new tab".to_string(),
            "open chrome and search wikipedia".to_string(),
            "new tab".to_string(),
            "open chrome and search youtube".to_string(),
        ];
        let batch = collect_browser_tab_batch(&cmds, 0).expect("expected batch");
        assert_eq!(batch.service, "chrome");
        assert_eq!(batch.profile, None);
        assert_eq!(batch.consumed, 5);
        assert_eq!(
            batch.urls,
            vec![
                "https://www.google.com/search?q=amazon",
                "https://www.google.com/search?q=wikipedia",
                "https://www.google.com/search?q=youtube",
            ]
        );
    }

    #[test]
    fn keeps_single_search_or_non_search_commands_unbatched() {
        let single = vec!["open chrome and search cats".to_string()];
        assert!(collect_browser_tab_batch(&single, 0).is_none());

        let with_next = vec![
            "open chrome and search cats".to_string(),
            "new tab".to_string(),
            "next tab".to_string(),
        ];
        assert!(collect_browser_tab_batch(&with_next, 0).is_none());
    }
}
