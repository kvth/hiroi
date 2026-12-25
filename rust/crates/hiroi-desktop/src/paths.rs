//! Where Hiroi keeps its files on Linux, as the XDG base directories say (the Kotlin app's
//! Paths.kt, the same folders, so its users keep their settings and dictionaries).

use std::path::PathBuf;
use std::sync::OnceLock;

/// A folder all of them go under instead (`--self-test`'s own, so it never touches the user's):
/// `ROOT/config/hiroi`, `ROOT/data/hiroi`, `ROOT/cache/hiroi`
static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Puts the config, data and cache folders under `root`; only before they're first used
pub fn set_root(root: PathBuf) {
    let _ = ROOT.set(root);
}

/// The tests' own folders: config, data and cache under a temporary folder of the test process,
/// with a lock a test holds while it uses them, as the settings, dictionaries and comments in
/// them are shared (the Kotlin desktop's tests had the build's own XDG folders)
#[cfg(test)]
pub fn test_folders() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static SET: std::sync::Once = std::sync::Once::new();
    SET.call_once(|| {
        let root = std::env::temp_dir().join(format!("hiroi-desktop-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        set_root(root);
    });
    LOCK.lock().unwrap_or_else(|it| it.into_inner())
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// `$VARIABLE/hiroi` if it's an absolute path, else `~/FALLBACK/hiroi`
fn xdg(variable: &str, fallback: &str, root_name: &str) -> PathBuf {
    if let Some(root) = ROOT.get() {
        return root.join(root_name).join("hiroi");
    }
    let base = std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|it| it.is_absolute())
        .unwrap_or_else(|| home().join(fallback));
    base.join("hiroi")
}

/// The settings, a JSON file per settings group ([crate::json_store::JsonStore])
pub fn config() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config", "config")
}

/// The dictionaries, the lookups and the comments
pub fn data() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share", "data")
}

/// Screenshots on their way, Tatoeba's sentences
pub fn cache() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache", "cache")
}

/// The running Hiroi's socket ([crate::instance]), the Kotlin app's name in the same place, so the
/// two hand each other commands (only one of them runs at a time)
pub fn socket() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|it| it.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    dir.join(format!("hiroi-{}.sock", user_name()))
}

/// The user's name as Java's `user.name` gives it: from the environment, else the user's number
fn user_name() -> String {
    ["USER", "LOGNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|it| !it.is_empty()))
        .unwrap_or_else(|| {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata("/proc/self").map(|it| it.uid().to_string()).unwrap_or_default()
        })
}

/// Whether `program` is an executable file in a folder of `$PATH`
pub fn on_path(program: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .any(|dir| std::fs::metadata(dir.join(program)).is_ok_and(|it| it.is_file() && it.permissions().mode() & 0o111 != 0))
    })
}

/// The folder of the program running (`…/bin`), for what's installed beside it
pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

/// The variables the AppImage's AppRun sets for the libraries inside it, which the system's own
/// programs (Spectacle, notify-send, the browser…) mustn't get: they get them as they were before
/// (AppRun keeps each that was set as `HIROI_HOST_<NAME>`), or none
const APPIMAGE_VARIABLES: [&str; 6] = [
    "LD_LIBRARY_PATH",
    "GSETTINGS_SCHEMA_DIR",
    "GIO_MODULE_DIR",
    "GDK_PIXBUF_MODULE_FILE",
    "GST_PLUGIN_SYSTEM_PATH_1_0",
    "XDG_DATA_DIRS",
];

/// What the system's programs get in place of the AppImage's variables: each name with its value
/// or None to unset it; nothing outside an AppImage
pub fn host_environment() -> Vec<(&'static str, Option<std::ffi::OsString>)> {
    if std::env::var_os("HIROI_APPIMAGE").is_none() {
        return Vec::new();
    }
    APPIMAGE_VARIABLES
        .iter()
        .map(|name| (*name, std::env::var_os(format!("HIROI_HOST_{name}"))))
        .collect()
}

/// A command for a program of the system's, with the environment it had before the AppImage
pub trait HostCommand {
    fn host_environment(&mut self) -> &mut Self;
}

impl HostCommand for std::process::Command {
    fn host_environment(&mut self) -> &mut Self {
        for (name, value) in host_environment() {
            match value {
                Some(value) => self.env(name, value),
                None => self.env_remove(name),
            };
        }
        self
    }
}

impl HostCommand for tokio::process::Command {
    fn host_environment(&mut self) -> &mut Self {
        for (name, value) in host_environment() {
            match value {
                Some(value) => self.env(name, value),
                None => self.env_remove(name),
            };
        }
        self
    }
}

/// How GIO starts the browser and other apps: with the environment they had before the AppImage
pub fn launch_context() -> gtk::gio::AppLaunchContext {
    use gtk::prelude::*;
    let context = gtk::gio::AppLaunchContext::new();
    for (name, value) in host_environment() {
        match value {
            Some(value) => context.setenv(name, value),
            None => context.unsetenv(name),
        }
    }
    context
}
