//! Where Hams keeps its database, models and logs. Desktop apps use the OS data
//! folder; phones pass their sandbox folder to [`init`] before anything else.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Use `dir` as the data folder. Call once, before opening the store. Returns
/// false if a folder was already set.
pub fn init(dir: impl Into<PathBuf>) -> bool {
    DATA_DIR.set(dir.into()).is_ok()
}

/// `~/Library/Application Support/Hams` on macOS, `%APPDATA%\Hams` on Windows,
/// or whatever [`init`] was given.
pub fn data_dir() -> PathBuf {
    let dir = DATA_DIR
        .get()
        .cloned()
        .unwrap_or_else(|| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Hams"));
    private_dir(&dir);
    dir
}

/// Create `dir` readable by its owner only. The default (755) lets every other account on the
/// computer read the history database and logs inside it. Cheap and repeatable: it runs on every
/// call so a folder that was loosened, or made by an older version, is tightened again.
pub(crate) fn private_dir(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
}

pub fn database_path() -> PathBuf {
    data_dir().join("hams.sqlite3")
}

pub fn models_dir() -> PathBuf {
    // Hundreds of megabytes: not in the roaming profile, which company PCs copy to a server. Nor
    // in %LOCALAPPDATA%\Hams, where the installer puts the program.
    let base = match dirs::data_local_dir() {
        Some(local) if cfg!(target_os = "windows") && DATA_DIR.get().is_none() => local.join("com.wusla.hams"),
        _ => data_dir(),
    };
    let dir = base.join("models");
    private_dir(&dir);
    dir
}

pub fn logs_dir() -> PathBuf {
    let dir = data_dir().join("logs");
    private_dir(&dir);
    dir
}

#[cfg(all(test, unix))]
mod tests {
    use super::private_dir;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_data_folder_is_for_its_owner_only_even_if_it_was_made_open() {
        let dir = std::env::temp_dir().join(format!("hams-private-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        private_dir(&dir);
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        // A new folder starts closed too.
        let fresh = dir.join("logs");
        private_dir(&fresh);
        assert_eq!(std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777, 0o700);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
