// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The folders Options ▸ Files and Options ▸ Plot and Publish point at, as AutoCAD's search
//! paths: the Printer Configuration Search Path (plotter configurations), the Plot Style Table
//! Search Path and the default location for plot-to-file. User settings, kept in the user
//! profile by the host; "" means the default (a folder of the settings directory, or, for plot
//! to file, wherever the file dialog starts).

use std::path::PathBuf;
use std::sync::Mutex;

/// The longest folder path accepted.
pub const MAX_FOLDER_CHARS: usize = 1024;

/// A user folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    /// Plotter configurations (`<settings>/plotters`).
    Plotters,
    /// Plot style tables (`<settings>/plotstyles`).
    PlotStyles,
    /// Where Plot to file suggests saving (no default folder).
    PlotToFile,
}

impl Folder {
    pub const ALL: [Folder; 3] = [Folder::Plotters, Folder::PlotStyles, Folder::PlotToFile];

    /// The name the OPTIONS JSON form and the profile use.
    pub fn key(self) -> &'static str {
        match self {
            Folder::Plotters => "plottersFolder",
            Folder::PlotStyles => "plotStylesFolder",
            Folder::PlotToFile => "plotToFileFolder",
        }
    }

    /// The folder `key` names ([`Self::key`]).
    pub fn from_key(key: &str) -> Option<Folder> {
        Folder::ALL.into_iter().find(|f| f.key() == key)
    }

    /// The settings-directory folder used when none is set.
    fn default_name(self) -> Option<&'static str> {
        match self {
            Folder::Plotters => Some("plotters"),
            Folder::PlotStyles => Some("plotstyles"),
            Folder::PlotToFile => None,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

static CHOSEN: Mutex<[String; 3]> = Mutex::new([String::new(), String::new(), String::new()]);

/// The folder the user chose for `f` ("" for the default).
pub fn get(f: Folder) -> String {
    CHOSEN.lock().map(|g| g[f.index()].clone()).unwrap_or_default()
}

/// A folder path the user may choose: "" (the default), or an absolute path of one line.
pub fn check(path: &str) -> Result<String, String> {
    let p = path.trim();
    if p.is_empty() {
        return Ok(String::new());
    }
    if p.chars().count() > MAX_FOLDER_CHARS || p.chars().any(char::is_control) {
        return Err(format!("a folder path must be one line of at most {MAX_FOLDER_CHARS} characters"));
    }
    if !std::path::Path::new(p).is_absolute() {
        return Err(format!("`{p}` is not a full folder path"));
    }
    Ok(p.to_string())
}

/// Choose the folder for `f` ("" for the default).
pub fn set(f: Folder, path: &str) -> Result<(), String> {
    let p = check(path)?;
    let changed = match CHOSEN.lock() {
        Ok(mut g) => {
            let changed = g[f.index()] != p;
            g[f.index()] = p;
            changed
        }
        Err(_) => false,
    };
    // Tables in a newly chosen plot style folder are offered at once.
    if changed && f == Folder::PlotStyles {
        crate::cmd::plotstyle_folder::reload();
    }
    Ok(())
}

/// The folder `f` uses: the user's choice, else its folder in the settings directory.
pub fn effective(f: Folder) -> Option<PathBuf> {
    let chosen = get(f);
    if !chosen.is_empty() {
        return Some(PathBuf::from(chosen));
    }
    default_path(f)
}

/// The folder `f` uses when the user chose none (none for Plot to file).
pub fn default_path(f: Folder) -> Option<PathBuf> {
    Some(crate::settings_dir::current()?.join(f.default_name()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_must_be_full_paths_of_one_line() {
        assert_eq!(check("  "), Ok(String::new()));
        assert!(check("relative/dir").is_err());
        assert!(check("/a\nb").is_err());
        assert!(check(&format!("/{}", "x".repeat(MAX_FOLDER_CHARS))).is_err());
        #[cfg(unix)]
        assert_eq!(check(" /srv/plot styles "), Ok("/srv/plot styles".into()));
        #[cfg(windows)]
        assert_eq!(check(r" C:\Plot Styles "), Ok(r"C:\Plot Styles".into()));
        assert_eq!(Folder::from_key("plotStylesFolder"), Some(Folder::PlotStyles));
        assert_eq!(Folder::from_key("nope"), None);
    }
}
