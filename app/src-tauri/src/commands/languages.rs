use std::fs;
use std::io;
use std::path::PathBuf;

use formats::localization::{LANGUAGE_LIST, LANGUAGES, main_file, pack};
use kspkg::{Package, PackageBuilder, Source};
use serde::Serialize;
use tauri::State;

use crate::commands::mods;
use crate::error::{Error, Result};
use crate::game::mods_folder;
use crate::state::{App, Open};

/// Mounted last, so that other mods do not disturb it.
const FILE_NAME: &str = "zz-languages.kspkg";

#[derive(Serialize)]
pub struct GameLanguages {
    languages: Vec<GameLanguage>,
    problem: Option<Problem>,
}

/// Why the installed pack should be installed again.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Problem {
    /// The game takes the language list from somewhere else.
    Overridden,
    /// The pack was made for another version of the game or of this app.
    Outdated,
}

#[derive(Serialize)]
struct GameLanguage {
    code: &'static str,
    name: &'static str,
    translated: usize,
    total: usize,
    installed: bool,
}

fn pack_path() -> Result<PathBuf> {
    Ok(mods_folder().ok_or(Error::NoGame)?.join(FILE_NAME))
}

#[tauri::command(async)]
pub fn languages(app: State<App>) -> Result<GameLanguages> {
    let stock = app.stock()?;
    let read = |path: &str| stock.package.read(stock.package.find(path)?).ok();
    let installed = Package::open(pack_path()?).ok();
    // Kunos may ship one of these languages one day; theirs is the better one then.
    let missing = LANGUAGES.iter().filter(|language| stock.package.find(&main_file(language.code)).is_none());
    let languages: Vec<GameLanguage> = missing
        .map(|language| {
            let coverage = language.coverage(read)?;
            Ok(GameLanguage {
                code: language.code,
                name: language.name,
                translated: coverage.translated,
                total: coverage.total,
                installed: installed
                    .as_ref()
                    .is_some_and(|package| package.find(&main_file(language.code)).is_some()),
            })
        })
        .collect::<Result<_>>()?;
    let problem = match &installed {
        Some(package) => find_problem(&app, &stock, package, &languages)?,
        None => None,
    };
    Ok(GameLanguages { languages, problem })
}

fn find_problem(
    app: &App,
    stock: &Open,
    installed: &Package,
    languages: &[GameLanguage],
) -> Result<Option<Problem>> {
    if mods::used_mod(app, LANGUAGE_LIST)?.as_deref() != Some(installed.path()) {
        return Ok(Some(Problem::Overridden));
    }
    let codes: Vec<String> = languages
        .iter()
        .filter(|language| language.installed)
        .map(|language| language.code.to_owned())
        .collect();
    for (name, data) in pack(&codes, |path| stock.package.read(stock.package.find(path)?).ok())? {
        let same = match installed.find(&name) {
            Some(file) => installed.read(file)? == data,
            None => false,
        };
        if !same {
            return Ok(Some(Problem::Outdated));
        }
    }
    Ok(None)
}

/// Replaces the language pack; without languages it is removed.
#[tauri::command(async)]
pub fn install_languages(app: State<App>, codes: Vec<String>) -> Result<Option<mods::Built>> {
    let path = pack_path()?;
    if codes.is_empty() {
        let _changing = app.mods.lock().unwrap();
        return match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(None),
        };
    }
    let stock = app.stock()?;
    let mut builder = PackageBuilder::default();
    for (name, data) in pack(&codes, |path| stock.package.read(stock.package.find(path)?).ok())? {
        builder.add(&name, Source::Bytes(data))?;
    }
    let built = mods::write(&app, builder, &path, |_| true)?;
    Ok(built.map(|built| mods::Built::new(&path, built)))
}
