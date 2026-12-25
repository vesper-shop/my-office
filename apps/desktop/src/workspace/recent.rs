//! Recently opened files, newest first, kept in the user's config directory.

use std::path::{Path, PathBuf};

const LIMIT: usize = 12;

/// The default list is empty and is not kept.
#[derive(Default)]
pub struct Recent {
    file: Option<PathBuf>,
    paths: Vec<PathBuf>,
}

impl Recent {
    /// The list kept in `file`, without the files that are gone.
    pub fn load(file: PathBuf) -> Self {
        let paths: Vec<PathBuf> = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file: Some(file),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_files_are_kept_without_repeats() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("my-office").join("recent.json");
        let mut recent = Recent::load(file.clone());
        assert!(recent.paths().is_empty());

        let paths: Vec<_> = (0..LIMIT + 2)
            .map(|i| {
                let path = dir.path().join(format!("{i}.txt"));
                std::fs::write(&path, "").unwrap();
                path
            })
            .collect();
        paths.iter().for_each(|path| recent.push(path));
        recent.push(&paths[5]);
        std::fs::remove_file(&paths[4]).unwrap();

        let kept = Recent::load(file);
        assert_eq!(kept.paths().len(), LIMIT - 1);
        assert_eq!(kept.paths()[..2], [paths[5].clone(), paths[13].clone()]);
        assert!(!kept.paths().contains(&paths[4]));
    }
}
