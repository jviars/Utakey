//! Keeping files safe. What you practised can't be made again, so a save never
//! leaves half a file behind, and a file that can't be read is set aside
//! instead of being written over.

use std::path::Path;

use serde::{de::DeserializeOwned, Serialize};

/// read a saved file; a missing one is simply a fresh start
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let why = match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(value) => return value,
            Err(e) => e.to_string(),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return T::default(),
        Err(e) => e.to_string(),
    };
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let aside = path.with_extension(format!("unreadable-{seconds}.json"));
    eprintln!("could not read {} ({why}); keeping it as {}", path.display(), aside.display());
    let _ = std::fs::rename(path, aside);
    T::default()
}

/// write beside the old file, then swap the new one in
pub fn save<T: Serialize>(path: &Path, value: &T) {
    let Ok(text) = serde_json::to_string_pretty(value) else { return };
    keep(path, &text);
}

/// the same, for what is long and never read by people
pub fn save_small<T: Serialize>(path: &Path, value: &T) {
    let Ok(text) = serde_json::to_string(value) else { return };
    keep(path, &text);
}

fn keep(path: &Path, text: &str) {
    let fresh = path.with_extension("tmp");
    if let Err(e) = std::fs::write(&fresh, text).and_then(|()| std::fs::rename(&fresh, path)) {
        eprintln!("could not save {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_file_is_kept() {
        let dir = std::env::temp_dir().join(format!("subarashi-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("library.json");

        assert_eq!(load::<Vec<u32>>(&path), Vec::<u32>::new());
        save(&path, &vec![1u32, 2, 3]);
        assert_eq!(load::<Vec<u32>>(&path), vec![1, 2, 3]);

        std::fs::write(&path, "[1, 2, 3").unwrap();
        assert_eq!(load::<Vec<u32>>(&path), Vec::<u32>::new());
        save(&path, &Vec::<u32>::new());
        let kept = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().contains("unreadable"))
            .map(|f| std::fs::read_to_string(f.path()).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(kept, vec!["[1, 2, 3".to_string()]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
