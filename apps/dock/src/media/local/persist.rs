//! The local player's state kept across restarts:
//! `%LOCALAPPDATA%\Muelle\local-music.json`.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::RepeatMode;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum PersistedRepeat {
    #[default]
    Off,
    All,
    One,
}

impl From<RepeatMode> for PersistedRepeat {
    fn from(mode: RepeatMode) -> Self {
        match mode {
            RepeatMode::Off => Self::Off,
            RepeatMode::All => Self::All,
            RepeatMode::One => Self::One,
        }
    }
}

impl From<PersistedRepeat> for RepeatMode {
    fn from(mode: PersistedRepeat) -> Self {
        match mode {
            PersistedRepeat::Off => Self::Off,
            PersistedRepeat::All => Self::All,
            PersistedRepeat::One => Self::One,
        }
    }
}

/// Last selected/playing local track & progress remembered across restarts
/// while "always show local music" is enabled: `%LOCALAPPDATA%\Muelle\local-music.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct PersistedPlayback {
    pub(super) path: Option<String>,
    pub(super) position_ticks: i64,
    pub(super) duration_ticks: i64,
    pub(super) shuffle: bool,
    pub(super) repeat: PersistedRepeat,
}

impl PersistedPlayback {
    pub(super) fn default_path() -> Option<PathBuf> {
        Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join("Muelle\\local-music.json"))
    }

    pub(super) fn load_from(path: &Path) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub(super) fn save_to(&self, path: &Path) {
        if let Some(folder) = path.parent() {
            let _ = fs::create_dir_all(folder);
        }
        let Ok(bytes) = serde_json::to_vec(self) else {
            return;
        };
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &bytes).is_ok() {
            if fs::rename(&tmp, path).is_err() {
                let _ = fs::write(path, &bytes);
                let _ = fs::remove_file(&tmp);
            }
        } else {
            let _ = fs::write(path, &bytes);
        }
    }
}
