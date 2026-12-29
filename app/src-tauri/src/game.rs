//! Finds the installed game through Steam.

use std::fs;
use std::path::{Path, PathBuf};

use known_folders::{KnownFolder, get_known_folder_path};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const APP_ID: &str = "3058630";
pub const PACKAGE: &str = "content.kspkg";
pub const EXECUTABLE: &str = "AssettoCorsaEVO.exe";

#[derive(Debug, Clone)]
pub struct Game {
    pub folder: PathBuf,
    /// Steam build number.
    pub build: Option<String>,
}

impl Game {
    pub fn find() -> Option<Self> {
        let steam: String = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .ok()?
            .get_value("SteamPath")
            .ok()?;
        let libraries = fs::read_to_string(Path::new(&steam).join("steamapps/libraryfolders.vdf")).ok()?;
        values(&libraries, "path").map(PathBuf::from).find_map(|library| Self::in_library(&library))
    }

    fn in_library(library: &Path) -> Option<Self> {
        let apps = library.join("steamapps");
        let manifest = fs::read_to_string(apps.join(format!("appmanifest_{APP_ID}.acf"))).ok()?;
        let folder = apps.join("common").join(values(&manifest, "installdir").next()?);
        let build = values(&manifest, "buildid").next();
        Self::at(folder).map(|game| Self { build, ..game })
    }

    /// The game in a folder the user picked.
    pub fn at(folder: PathBuf) -> Option<Self> {
        folder.join(PACKAGE).is_file().then_some(Self { folder, build: None })
    }

    pub fn package(&self) -> PathBuf {
        self.folder.join(PACKAGE)
    }

    pub fn executable(&self) -> PathBuf {
        self.folder.join(EXECUTABLE)
    }
}

/// Where the game looks for mods.
pub fn mods_folder() -> Option<PathBuf> {
    Some(get_known_folder_path(KnownFolder::SavedGames)?.join("ACE").join("mods"))
}

/// Values of every `"key" "value"` pair in a Valve KeyValues file.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    text.lines().filter_map(move |line| {
        let mut parts = line.trim().strip_prefix('"')?.splitn(2, '"');
        if !parts.next()?.eq_ignore_ascii_case(key) {
            return None;
        }
        let value = parts.next()?.trim().strip_prefix('"')?.strip_suffix('"')?;
        Some(value.replace(r"\\", r"\"))
    })
}

#[cfg(test)]
mod tests {
    use super::values;

    #[test]
    fn reads_library_folders() {
        let text = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\"\n\t}\n}\n";
        let paths: Vec<_> = values(text, "path").collect();
        assert_eq!(paths, [r"C:\Program Files (x86)\Steam", r"D:\Games"]);
        assert_eq!(values(text, "label").collect::<Vec<_>>(), [""]);
    }
}
