//! Translated UI text: the English source string is the key (gettext style), so an untranslated string stays readable.

use std::{
    cell::Cell,
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    #[default]
    English,
    Polish,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Polish];

    /// The language's own name, shown untranslated so a user who cannot read the current one finds theirs.
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Polish => "Polski",
        }
    }

    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Polish => "pl",
        }
    }

    pub const fn decimal_separator(self) -> &'static str {
        match self {
            Self::English => ".",
            Self::Polish => ",",
        }
    }

    pub const fn group_separator(self) -> &'static str {
        match self {
            Self::English => ",",
            Self::Polish => " ",
        }
    }

    fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    const fn index(self) -> u8 {
        self as u8
    }

    /// `pl_PL.UTF-8`, `pl`, `en_GB@euro` and the like; `C` and `POSIX` are English.
    pub fn from_locale(locale: &str) -> Option<Self> {
        let code = locale.split(['_', '.', '@', '-']).next()?;
        Self::ALL
            .into_iter()
            .find(|lang| lang.code().eq_ignore_ascii_case(code))
    }
}

/// The saved choice: follow the system locale or a fixed language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LanguageChoice {
    #[default]
    System,
    Fixed(Language),
}

impl LanguageChoice {
    pub fn all() -> impl Iterator<Item = Self> {
        std::iter::once(Self::System).chain(Language::ALL.map(Self::Fixed))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => tr("System"),
            Self::Fixed(lang) => lang.native_name(),
        }
    }

    /// Settings value: 0 follows the system, then 1 + the `Language` index.
    pub fn from_setting(value: u8) -> Self {
        match value.checked_sub(1) {
            None => Self::System,
            Some(index) => Self::Fixed(Language::from_index(index)),
        }
    }

    pub const fn setting(self) -> u8 {
        match self {
            Self::System => 0,
            Self::Fixed(lang) => lang.index() + 1,
        }
    }

    pub fn resolve(self) -> Language {
        match self {
            Self::Fixed(lang) => lang,
            Self::System => system_language(),
        }
    }
}

/// Tests always see English, whatever locale the machine running them has.
#[cfg(test)]
fn system_language() -> Language {
    Language::English
}

#[cfg(not(test))]
fn system_language() -> Language {
    const LOCALE_VARS: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];
    LOCALE_VARS
        .iter()
        .filter_map(|var| std::env::var(var).ok())
        .find(|value| !value.is_empty())
        .and_then(|value| Language::from_locale(&value))
        .unwrap_or_default()
}

static GLOBAL: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static THREAD: Cell<Option<Language>> = const { Cell::new(None) };
}

/// The UI thread keeps its own copy so harness tests running side by side cannot change each other's language.
pub fn set_language(lang: Language) {
    THREAD.with(|cell| cell.set(Some(lang)));
    if !cfg!(test) {
        GLOBAL.store(lang.index(), Ordering::Relaxed);
    }
}

pub fn current() -> Language {
    THREAD
        .with(Cell::get)
        .unwrap_or_else(|| Language::from_index(GLOBAL.load(Ordering::Relaxed)))
}

/// One language file: plain texts at the top, texts that change with a count under `[plural]`.
#[derive(Debug, Default, serde::Deserialize)]
struct Catalog {
    /// English singular -> the forms of the language in the order `plural_form` numbers them.
    #[serde(default)]
    plural: HashMap<String, Vec<String>>,
    #[serde(flatten)]
    text: HashMap<String, String>,
}

fn catalog(lang: Language) -> Option<&'static Catalog> {
    static POLISH: OnceLock<Catalog> = OnceLock::new();
    match lang {
        Language::English => None,
        Language::Polish => Some(POLISH.get_or_init(|| parse(include_str!("../i18n/pl.toml")))),
    }
}

fn parse(source: &str) -> Catalog {
    toml::from_str(source).unwrap_or_else(|error| {
        tracing::error!("broken translation file: {error}");
        Catalog::default()
    })
}

/// Index of the plural form for `count`: English one / other, Polish one / few (2-4, not 12-14) / many.
fn plural_form(lang: Language, count: u64) -> usize {
    match lang {
        Language::English => usize::from(count != 1),
        Language::Polish if count == 1 => 0,
        Language::Polish if (2..=4).contains(&(count % 10)) && !(12..=14).contains(&(count % 100)) => 1,
        Language::Polish => 2,
    }
}

/// The text in the current language; English when there is no translation.
pub fn tr(english: &'static str) -> &'static str {
    catalog(current())
        .and_then(|catalog| catalog.text.get(english))
        .map_or(english, String::as_str)
}

/// `tr` for a key known only at run time (labels coming from the core crate).
pub fn tr_owned(english: &str) -> String {
    catalog(current())
        .and_then(|catalog| catalog.text.get(english))
        .map_or_else(|| english.to_owned(), String::clone)
}

fn fill(mut text: String, args: &[(&str, &str)]) -> String {
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

/// `tr` for a template with `{name}` placeholders, filled from `args`.
pub fn trf(english: &'static str, args: &[(&str, &str)]) -> String {
    fill(tr(english).to_owned(), args)
}

/// A text with a count: `{n}` is the count, other placeholders come from `args`.
pub fn trn(count: u64, one: &'static str, other: &'static str, args: &[(&str, &str)]) -> String {
    let lang = current();
    let form = plural_form(lang, count);
    let translated = catalog(lang)
        .and_then(|catalog| catalog.plural.get(one))
        .and_then(|forms| forms.get(form));
    let english = if form == 0 { one } else { other };
    let text = fill(translated.map_or(english, String::as_str).to_owned(), args);
    text.replace("{n}", &count.to_string())
}

#[cfg(test)]
mod tests {
    use super::{Language, LanguageChoice, parse, plural_form, set_language, tr, trf, trn};

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found: Vec<&str> = text
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn every_polish_entry_keeps_the_placeholders_of_its_key() {
        let catalog = parse(include_str!("../i18n/pl.toml"));
        assert!(catalog.text.len() > 100, "{} entries", catalog.text.len());
        for (english, polish) in &catalog.text {
            assert_eq!(placeholders(english), placeholders(polish), "{english} -> {polish}");
            assert!(!polish.trim().is_empty(), "{english}");
        }
        assert!(!catalog.plural.is_empty());
        for (english, forms) in &catalog.plural {
            assert_eq!(forms.len(), 3, "{english}");
            for form in forms {
                assert_eq!(placeholders(english), placeholders(form), "{english} -> {form}");
            }
        }
    }

    #[test]
    fn locales_and_settings_map_to_languages() {
        assert_eq!(Language::from_locale("pl_PL.UTF-8"), Some(Language::Polish));
        assert_eq!(Language::from_locale("en_GB@euro"), Some(Language::English));
        assert_eq!(Language::from_locale("C"), None);
        for choice in LanguageChoice::all() {
            assert_eq!(LanguageChoice::from_setting(choice.setting()), choice);
        }
        assert_eq!(
            LanguageChoice::from_setting(200),
            LanguageChoice::Fixed(Language::English)
        );
    }

    #[test]
    fn text_follows_the_language_of_the_thread() {
        set_language(Language::Polish);
        assert_eq!(tr("Copy"), "Kopiuj");
        assert_eq!(tr("no such text"), "no such text");
        assert_eq!(trf("Open with {app}", &[("app", "Kate")]), "Otwórz za pomocą Kate");
        set_language(Language::English);
        assert_eq!(trf("Open with {app}", &[("app", "Kate")]), "Open with Kate");
    }

    #[test]
    fn counts_pick_the_plural_form_of_the_language() {
        let polish: Vec<usize> = [1, 2, 4, 5, 12, 14, 21, 22, 25, 112, 122]
            .map(|n| plural_form(Language::Polish, n))
            .into();
        assert_eq!(polish, [0, 1, 1, 2, 2, 2, 2, 1, 2, 2, 1]);
        assert_eq!(plural_form(Language::English, 0), 1);
        set_language(Language::Polish);
        let items = |n| trn(n, "{n} item", "{n} items", &[]);
        assert_eq!(
            [items(1), items(3), items(5)],
            ["1 element", "3 elementy", "5 elementów"]
        );
        set_language(Language::English);
        assert_eq!([items(1), items(3)], ["1 item", "3 items"]);
    }
}
