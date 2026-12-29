//! Language packs: interface languages the game does not ship.
//!
//! A new language needs its own `.loc` files, which clash with nothing, and an entry in the
//! language list of the interface script, which is the only stock file a pack replaces. Both are
//! derived from the installed game, so a pack follows game updates: strings that are not translated
//! yet stay English.

use std::collections::HashMap;

#[derive(Debug, thiserror::Error)]
pub enum LocalizationError {
    #[error("the game has no {0}")]
    Missing(String),
    #[error("{0} is not text")]
    NotText(String),
    #[error("unknown language: {0}")]
    UnknownLanguage(String),
    #[error("this game version lists its languages in a way that is not supported yet")]
    UnknownScript,
}

pub struct Language {
    pub code: &'static str,
    /// Name in the language itself, as the game's settings show it.
    pub name: &'static str,
    font: Font,
    /// Translations in the order of [`PARTS`].
    strings: [&'static str; 4],
}

/// The game's own font covers Latin only.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Font {
    Stock,
    Roboto,
    /// The font the game uses for Chinese.
    Noto,
}

/// Suffixes of the files that make up a language.
const PARTS: [&str; 4] = ["", ".cars", ".tooltips", ".poi"];
/// The stock file with the list of languages, which a pack replaces.
pub const LANGUAGE_LIST: &str = r"uiresources\js\components.js";

macro_rules! language {
    ($code:literal, $name:literal, $font:ident) => {
        Language {
            code: $code,
            name: $name,
            font: Font::$font,
            strings: [
                include_str!(concat!("../../../locales/game/", $code, "/main.loc")),
                include_str!(concat!("../../../locales/game/", $code, "/cars.loc")),
                include_str!(concat!("../../../locales/game/", $code, "/tooltips.loc")),
                include_str!(concat!("../../../locales/game/", $code, "/poi.loc")),
            ],
        }
    };
}

pub static LANGUAGES: [Language; 8] = [
    language!("ru", "РУССКИЙ", Roboto),
    language!("uk", "УКРАЇНСЬКА", Roboto),
    language!("pl", "POLSKI", Stock),
    language!("pt", "PORTUGUÊS (BRASIL)", Stock),
    language!("tr", "TÜRKÇE", Stock),
    language!("cs", "ČEŠTINA", Stock),
    language!("hu", "MAGYAR", Stock),
    language!("ja", "日本語", Noto),
];

/// How much of the installed game a language covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Coverage {
    pub translated: usize,
    pub total: usize,
}

/// Path of the main string file of a language.
pub fn main_file(code: &str) -> String {
    file(code, PARTS[0])
}

fn file(code: &str, part: &str) -> String {
    format!(r"uiresources\localization\{code}{part}.loc")
}

impl Language {
    pub fn find(code: &str) -> Option<&'static Self> {
        LANGUAGES.iter().find(|language| language.code == code)
    }

    /// `read` returns stock files of the game.
    pub fn coverage(&self, read: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Coverage, LocalizationError> {
        let mut coverage = Coverage::default();
        for (part, strings) in PARTS.iter().zip(self.strings) {
            let strings = parse(strings);
            let english = text(&read, file("en", part))?;
            for key in
                english.lines().filter_map(entry).filter(|(_, text)| !text.is_empty()).map(|(key, _)| key)
            {
                coverage.total += 1;
                coverage.translated += usize::from(strings.contains_key(key));
            }
        }
        Ok(coverage)
    }
}

/// Files of a mod that adds the given languages to the game; `read` returns stock files.
pub fn pack(
    codes: &[String],
    read: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<(String, Vec<u8>)>, LocalizationError> {
    let languages: Vec<&Language> = codes
        .iter()
        .map(|code| Language::find(code).ok_or_else(|| LocalizationError::UnknownLanguage(code.clone())))
        .collect::<Result<_, _>>()?;

    let mut files = Vec::new();
    for (at, part) in PARTS.iter().enumerate() {
        let english = text(&read, file("en", part))?;
        for language in &languages {
            let translated = translate(&english, &parse(language.strings[at]));
            files.push((file(language.code, part), translated.into_bytes()));
        }
    }
    let script = add_languages(&text(&read, LANGUAGE_LIST.to_owned())?, &languages)?;
    files.push((LANGUAGE_LIST.to_owned(), script.into_bytes()));
    Ok(files)
}

fn text(read: impl Fn(&str) -> Option<Vec<u8>>, path: String) -> Result<String, LocalizationError> {
    match read(&path).map(String::from_utf8) {
        Some(Ok(text)) => Ok(text),
        Some(Err(_)) => Err(LocalizationError::NotText(path)),
        None => Err(LocalizationError::Missing(path)),
    }
}

/// Key and text of a line, `None` for comments and blank lines.
fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start_matches('\u{FEFF}').trim();
    if line.starts_with('#') {
        return None;
    }
    let (key, text) = line.split_once('=')?;
    let key = key.trim();
    (!key.is_empty()).then_some((key, text))
}

fn parse(strings: &str) -> HashMap<&str, &str> {
    strings.lines().filter_map(entry).collect()
}

/// The English file with its texts replaced; order, comments and line ends stay.
fn translate(english: &str, strings: &HashMap<&str, &str>) -> String {
    let mut out = String::with_capacity(english.len() * 2);
    for line in english.split_inclusive('\n') {
        match entry(line).and_then(|(key, _)| strings.get_key_value(key)) {
            Some((key, text)) => {
                let end = line.trim_end_matches(['\r', '\n']).len();
                out.extend([key, "=", text, &line[end..]]);
            }
            None => out.push_str(line),
        }
    }
    out
}

/// Adds languages to the settings slider, to the table of their names, and gives them a font.
fn add_languages(script: &str, languages: &[&Language]) -> Result<String, LocalizationError> {
    // The slider is part of a template inside a string literal, hence the escaped quotes.
    let slider = after(script, 0, r#"id=\"sliderLanguage\""#)?;
    let list = after(script, slider, "values='[")?;
    let list_end = list + script[list..].find("]'").ok_or(LocalizationError::UnknownScript)?;
    let names = after(script, list_end, "const languages = {")?;

    let mut out = String::with_capacity(script.len() + 4096);
    out.push_str(&font_script(languages));
    out.push_str(&script[..list_end]);
    for language in languages {
        out.push_str(&format!(r#", \"{}\""#, language.code));
    }
    out.push_str(&script[list_end..names]);
    for language in languages {
        out.push_str(&format!("\"{}\": \"{}\",", language.code, language.name));
    }
    out.push_str(&script[names..]);
    Ok(out)
}

/// Position right after `needle`.
fn after(text: &str, from: usize, needle: &str) -> Result<usize, LocalizationError> {
    let at = text[from..].find(needle).ok_or(LocalizationError::UnknownScript)?;
    Ok(from + at + needle.len())
}

/// Style sheet for languages the stock font cannot show, in the way the game does it for Chinese.
fn font_script(languages: &[&Language]) -> String {
    const ROBOTO: [(u16, &str); 7] = [
        (100, "light"),
        (300, "light"),
        (400, "regular"),
        (500, "medium"),
        (600, "bold"),
        (700, "bold"),
        (900, "black"),
    ];
    let mut css = String::new();
    if languages.iter().any(|language| language.font == Font::Roboto) {
        for (weight, name) in ROBOTO {
            css.push_str(&format!(
                "@font-face{{font-family:'kspkg-roboto';src:url('/fonts/roboto-{name}.ttf');font-weight:{weight}}}"
            ));
        }
    }
    for language in languages {
        let family = match language.font {
            Font::Stock => continue,
            Font::Roboto => "kspkg-roboto",
            Font::Noto => "noto",
        };
        css.push_str(&format!("html[lang='{}']:root{{--font-family-main:'{family}'}}", language.code));
    }
    if css.is_empty() {
        return css;
    }
    format!(
        "(function () {{ const style = document.createElement(\"style\"); style.textContent = \"{css}\"; \
         document.head.appendChild(style); }})();\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK_SCRIPT: &str = r#"var t = "<ks-slider id=\"sliderLanguage\" values='[\"en\", \"cn\"]'>";
const languages = {
    "en": "ENGLISH"
};"#;

    fn stock(path: &str) -> Option<Vec<u8>> {
        let text = match path {
            LANGUAGE_LIST => STOCK_SCRIPT,
            r"uiresources\localization\en.loc" => {
                "# Menu\r\nbtnBack=BACK\r\n\r\nnotTranslatedYet=NEW\r\nempty=\r\n"
            }
            r"uiresources\localization\en.cars.loc" => "brand_abarth=Abarth\n",
            r"uiresources\localization\en.tooltips.loc" | r"uiresources\localization\en.poi.loc" => "",
            _ => return None,
        };
        Some(text.as_bytes().to_vec())
    }

    #[test]
    fn packs_follow_the_installed_game() {
        let files: HashMap<_, _> =
            pack(&["ru".to_owned(), "pl".to_owned()], stock).unwrap().into_iter().collect();
        assert_eq!(files.len(), 9);
        let russian = std::str::from_utf8(&files[r"uiresources\localization\ru.loc"]).unwrap();
        assert_eq!(russian, "# Menu\r\nbtnBack=НАЗАД\r\n\r\nnotTranslatedYet=NEW\r\nempty=\r\n");

        let script = std::str::from_utf8(&files[LANGUAGE_LIST]).unwrap();
        assert!(script.contains(r#"values='[\"en\", \"cn\", \"ru\", \"pl\"]'"#));
        assert!(script.contains(r#"{"ru": "РУССКИЙ","pl": "POLSKI","#));
        assert!(script.contains("html[lang='ru']:root"));
        assert!(!script.contains("html[lang='pl']:root"));
    }

    #[test]
    fn new_strings_lower_the_coverage() {
        let coverage = Language::find("ru").unwrap().coverage(stock).unwrap();
        assert_eq!(coverage, Coverage { translated: 2, total: 3 });
    }

    #[test]
    fn changed_scripts_are_refused() {
        let read = |path: &str| match path {
            LANGUAGE_LIST => Some(b"nothing here".to_vec()),
            _ => stock(path),
        };
        assert!(matches!(pack(&["ru".to_owned()], read), Err(LocalizationError::UnknownScript)));
        assert!(matches!(pack(&["xx".to_owned()], stock), Err(LocalizationError::UnknownLanguage(_))));
        assert!(matches!(pack(&["ru".to_owned()], |_| None), Err(LocalizationError::Missing(_))));
    }
}
