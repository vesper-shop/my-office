//! Recently opened files, newest first, kept in the user's config directory.

use std::path::{Path, PathBuf};

const LIMIT: usize = 12;

pub struct Recent {
    file: Option<PathBuf>,
    paths: Vec<PathBuf>,
}

impl Recent {
    pub fn load() -> Self {
        let file = dirs::config_dir().map(|dir| dir.join("my-office").join("recent.json"));
        let paths: Vec<PathBuf> = file
            .as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file,
            paths: paths.into_iter().filter(|p| p.exists()).collect(),
        }
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn push(&mut self, path: &Path) {
        self.paths.retain(|p| p != path);
        self.paths.insert(0, path.to_path_buf());
        self.paths.truncate(LIMIT);
        let Some(file) = &self.file else { return };
        // The list is a convenience: failing to persist it must not interrupt editing.
        if let Some(dir) = file.parent()
            && std::fs::create_dir_all(dir).is_ok()
            && let Ok(json) = serde_json::to_vec_pretty(&self.paths)
        {
            let _ = std::fs::write(file, json);
        }
    }
}
