//! settings.json in the app data folder. `#[serde(default)]` so an older or hand-edited file still
//! loads (same approach as radio-bridge's settings).

use serde::{Deserialize, Serialize};

use super::paths;

pub const MAX_RECENT: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// None = whole CPU ("Automática"); Some(n) caps the threads.
    pub threads: Option<u32>,
    /// None = Documentos\Transcripciones.
    pub output_dir: Option<String>,
    pub recent: Vec<Recent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Recent {
    pub title: String,
    pub path: String,
    pub url: String,
    /// Unix seconds.
    pub created: u64,
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(paths::data_dir().join("settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let dir = paths::data_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("settings.json"), serde_json::to_string_pretty(self).unwrap())
    }

    pub fn output_dir(&self) -> std::path::PathBuf {
        self.output_dir.as_ref().filter(|s| !s.trim().is_empty()).map(Into::into).unwrap_or_else(paths::default_output_dir)
    }

    pub fn add_recent(&mut self, r: Recent) {
        self.recent.retain(|x| x.path != r.path);
        self.recent.insert(0, r);
        self.recent.truncate(MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_partial_files_load() {
        let s: Settings = serde_json::from_str(r#"{"threads": 4}"#).unwrap();
        assert_eq!(s.threads, Some(4));
        assert!(s.recent.is_empty());
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn recent_is_capped_and_deduped() {
        let mut s = Settings::default();
        for i in 0..12 {
            s.add_recent(Recent { title: format!("{i}"), path: format!("/d/{i}.docx"), url: String::new(), created: i });
        }
        s.add_recent(Recent { title: "again".into(), path: "/d/5.docx".into(), url: String::new(), created: 99 });
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0].title, "again");
        assert_eq!(s.recent.iter().filter(|r| r.path == "/d/5.docx").count(), 1);
    }
}
