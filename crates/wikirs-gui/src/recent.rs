//! `<state dir>/wikirs/recent.json` (docs/spec/wiki-selection.md#user-level-files-per-machine-outside-any-wiki):
//! recently opened Wikis, and the windows to reopen at the next launch.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How many recent Wikis are remembered.
const MAX: usize = 10;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recent {
    /// Wiki roots, latest first.
    pub wikis: Vec<PathBuf>,
    /// The roots open in the app's last session, in opening order.
    pub windows: Vec<PathBuf>,
}

impl Recent {
    /// Missing or unreadable means empty.
    #[must_use]
    pub fn load(file: &Path) -> Self {
        std::fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Writes the file whole (temp file, then rename).
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension(format!("tmp{}", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, file)
    }

    /// Puts `root` first.
    pub fn opened(&mut self, root: &Path) {
        self.wikis.retain(|w| w != root);
        self.wikis.insert(0, root.to_path_buf());
        self.wikis.truncate(MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_latest_first_without_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("state").join("recent.json");
        assert_eq!(Recent::load(&file), Recent::default(), "missing is empty");
        let mut recent = Recent::default();
        for n in 0..12 {
            recent.opened(Path::new(&format!("/w{n}")));
        }
        recent.opened(Path::new("/w5"));
        recent.save(&file).unwrap();
        let loaded = Recent::load(&file);
        assert_eq!(loaded, recent);
        assert_eq!(loaded.wikis.len(), MAX);
        assert_eq!(loaded.wikis[..2], [Path::new("/w5"), Path::new("/w11")]);
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Recent::load(&file), Recent::default());
    }
}
