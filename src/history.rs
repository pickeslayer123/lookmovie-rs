// history.rs
// Tiny persisted "recently watched" list.
//
// Stored as JSON in %APPDATA%\lookmovie-rs\recent.json on Windows. Failures
// are non-fatal: the app still works with an empty/in-memory list.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::types::MediaStub;

const MAX_RECENT: usize = 12;

#[derive(Debug, Default, Serialize, Deserialize)]
struct HistoryFile {
    version: u32,
    items: Vec<MediaStub>,
}

pub fn load() -> Vec<MediaStub> {
    let Some(path) = history_path() else {
        return vec![];
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return vec![];
    };
    let Ok(file) = serde_json::from_str::<HistoryFile>(&text) else {
        return vec![];
    };
    dedupe(file.items)
}

pub fn save(items: &[MediaStub]) {
    let Some(path) = history_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = HistoryFile {
        version: 1,
        items: items.to_vec(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&file) {
        if let Err(e) = std::fs::write(&path, text) {
            tracing::warn!("could not save recently watched list: {e}");
        }
    }
}

/// Insert at the front, remove an older entry for the same slug, cap the list.
pub fn remember(items: &mut Vec<MediaStub>, stub: MediaStub) {
    items.retain(|item| item.slug != stub.slug);
    items.insert(0, stub);
    items.truncate(MAX_RECENT);
}

fn dedupe(items: Vec<MediaStub>) -> Vec<MediaStub> {
    let mut out = Vec::new();
    for item in items {
        if item.slug.is_empty()
            || out
                .iter()
                .any(|existing: &MediaStub| existing.slug == item.slug)
        {
            continue;
        }
        out.push(item);
        if out.len() == MAX_RECENT {
            break;
        }
    }
    out
}

fn history_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())?;
    Some(base.join("lookmovie-rs").join("recent.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MediaKind;

    fn stub(slug: &str, title: &str) -> MediaStub {
        MediaStub {
            kind: MediaKind::Movie,
            title: title.to_owned(),
            slug: slug.to_owned(),
            poster_url: None,
            year: None,
            rating: None,
        }
    }

    #[test]
    fn remember_dedupes_and_keeps_newest_first() {
        let mut items = vec![stub("a", "A"), stub("b", "B")];
        remember(&mut items, stub("a", "A newer"));
        assert_eq!(items[0].slug, "a");
        assert_eq!(items[0].title, "A newer");
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn remember_caps_the_list() {
        let mut items = Vec::new();
        for i in 0..20 {
            remember(&mut items, stub(&format!("s{i}"), &format!("S{i}")));
        }
        assert_eq!(items.len(), MAX_RECENT);
        assert_eq!(items[0].slug, "s19");
    }
}
