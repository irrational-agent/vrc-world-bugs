//! What the person has chosen, and up to which moment photos have been looked at.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::hotkey::Hotkey;
use crate::language::Language;

/// Which photos made with VRChat's camera become reports by themselves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Photos {
    /// Only from worlds that ask for reports: a photo from another world is hardly about a bug.
    #[default]
    CollectingWorlds,
    AllWorlds,
    Never,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey: Hotkey,
    pub photos: Photos,
    /// Whether to ask for a comment over the game right after the key was pressed.
    pub ask_comment: bool,
    /// Whether new reports go to the author of the world. Nothing goes before the person has agreed.
    pub send: bool,
    /// None follows Windows.
    pub language: Option<Language>,
    /// Photos up to this moment, in Unix milliseconds, have been taken in or turned down.
    pub photos_until: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::default(),
            photos: Photos::default(),
            ask_comment: true,
            send: true,
            language: None,
            photos_until: 0,
        }
    }
}

pub struct File(PathBuf);

impl File {
    pub fn new(home: &Path) -> Self {
        Self(home.join("settings.json"))
    }

    pub fn read(&self) -> Settings {
        std::fs::read(&self.0).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn write(&self, settings: &Settings) -> anyhow::Result<()> {
        let fresh = self.0.with_extension("json.new");
        std::fs::write(&fresh, serde_json::to_vec_pretty(settings)?)?;
        Ok(std::fs::rename(&fresh, &self.0)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_restart_and_a_missing_field() {
        let dir = tempfile::tempdir().unwrap();
        let file = File::new(dir.path());
        assert_eq!(file.read(), Settings::default());
        let language = Some(Language::English);
        let settings =
            Settings { ask_comment: false, photos: Photos::Never, language, photos_until: 5, ..Default::default() };
        file.write(&settings).unwrap();
        assert_eq!(file.read(), settings);
        std::fs::write(dir.path().join("settings.json"), r#"{"photos":"all_worlds"}"#).unwrap();
        assert_eq!(file.read(), Settings { photos: Photos::AllWorlds, ..Default::default() });
    }
}
