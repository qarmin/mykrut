//! Readable type names ("Plain text document", "Obraz PNG") from the shared-mime-info database, as Nautilus, Nemo and
//! cosmic-files show them, instead of the bare MIME type.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

/// Language code -> mime -> the comment, or `None` when the database has no entry.
type Cache = HashMap<&'static str, HashMap<String, Option<Arc<str>>>>;

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

const MIME_DIR: &str = "mime";
const ALIASES_FILE: &str = "aliases";
/// Unregistered subtypes often became registered ones without it (`text/x-rust` is `text/rust`).
const UNREGISTERED_PREFIX: &str = "x-";
const COMMENT_OPEN: &str = "<comment";
const COMMENT_CLOSE: &str = "</comment>";
const LANG_ATTR: &str = "xml:lang=\"";

/// The readable name of `mime` in the UI language, read once per type and language.
pub fn description(mime: &str) -> Option<Arc<str>> {
    // Tests keep the bare types so goldens do not depend on the machine's shared-mime-info.
    if cfg!(test) {
        return None;
    }
    let lang = crate::i18n::current().code();
    if let Some(found) = CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(lang)
        .and_then(|names| names.get(mime))
    {
        return found.clone();
    }
    let found = lookup(&database_dirs(), mime, lang).map(Arc::from);
    CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(lang)
        .or_default()
        .insert(mime.to_owned(), found.clone());
    found
}

/// `$XDG_DATA_HOME/mime` first, then every `$XDG_DATA_DIRS/mime`, like update-mime-database's readers.
fn database_dirs() -> Vec<PathBuf> {
    dirs::data_dir()
        .into_iter()
        .chain(mykrut_core::icon_theme::data_dirs())
        .map(|d| d.join(MIME_DIR))
        .collect()
}

/// The type itself, then what the `aliases` files map it to, then the subtype without `x-`.
fn lookup(dirs: &[PathBuf], mime: &str, lang: &str) -> Option<String> {
    if mime.contains("..") || mime.matches('/').count() != 1 {
        return None;
    }
    let read = |name: &str| {
        dirs.iter()
            .find_map(|dir| std::fs::read_to_string(type_file(dir, name)).ok())
            .and_then(|xml| comment(&xml, lang))
    };
    read(mime)
        .or_else(|| {
            dirs.iter()
                .find_map(|dir| alias_in(dir, mime))
                .and_then(|canonical| read(&canonical))
        })
        .or_else(|| {
            let (media, sub) = mime.split_once('/')?;
            read(&format!("{media}/{}", sub.strip_prefix(UNREGISTERED_PREFIX)?))
        })
}

/// The canonical type of `mime` in the `aliases` file of `dir` (lines `alias canonical`).
fn alias_in(dir: &Path, mime: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(ALIASES_FILE)).ok()?;
    text.lines()
        .filter_map(|line| line.split_once(' '))
        .find(|(alias, _)| *alias == mime)
        .map(|(_, canonical)| canonical.trim().to_owned())
}

fn type_file(dir: &Path, mime: &str) -> PathBuf {
    dir.join(format!("{mime}.xml"))
}

/// The `<comment>` in `lang`, else the untranslated one.
fn comment(xml: &str, lang: &str) -> Option<String> {
    let mut plain = None;
    let mut rest = xml;
    while let Some(start) = rest.find(COMMENT_OPEN) {
        let after = rest.get(start + COMMENT_OPEN.len()..)?;
        let tag_end = after.find('>')?;
        let attrs = after.get(..tag_end)?;
        let body = after.get(tag_end + 1..)?;
        let close = body.find(COMMENT_CLOSE)?;
        let text = unescape(body.get(..close)?.trim());
        match attrs.find(LANG_ATTR) {
            None => plain = plain.or(Some(text)),
            Some(at) => {
                let value = attrs.get(at + LANG_ATTR.len()..)?;
                if value.split('"').next() == Some(lang) {
                    return Some(text);
                }
            }
        }
        rest = body.get(close + COMMENT_CLOSE.len()..)?;
    }
    plain
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::{comment, lookup};

    const PLAIN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<mime-type xmlns="http://www.freedesktop.org/standards/shared-mime-info" type="text/plain">
  <comment>Plain text document</comment>
  <comment xml:lang="pl">Zwykły dokument tekstowy</comment>
  <comment xml:lang="pt-BR">Documento de texto simples</comment>
  <glob pattern="*.txt"/>
</mime-type>"#;

    #[test]
    fn the_comment_in_the_language_wins_over_the_plain_one() {
        assert_eq!(comment(PLAIN, "pl").as_deref(), Some("Zwykły dokument tekstowy"));
        assert_eq!(comment(PLAIN, "en").as_deref(), Some("Plain text document"));
        assert_eq!(comment(PLAIN, "pt").as_deref(), Some("Plain text document"));
        assert_eq!(comment("<comment>A &amp; B</comment>", "en").as_deref(), Some("A & B"));
        assert_eq!(comment("<mime-type/>", "en"), None);
    }

    #[test]
    fn the_first_database_folder_holding_the_type_answers() {
        let root = crate::tests::test_root().join(format!("mykrut-mime-names-{}", std::process::id()));
        let (first, second) = (root.join("one"), root.join("two"));
        std::fs::create_dir_all(second.join("text")).unwrap();
        std::fs::create_dir_all(&first).unwrap();
        std::fs::write(second.join("text/plain.xml"), PLAIN).unwrap();
        std::fs::write(second.join("text/rust.xml"), "<comment>Rust source code</comment>").unwrap();
        std::fs::write(first.join("aliases"), "text/x-plain text/plain\n").unwrap();
        let dirs = [first, second];
        assert_eq!(
            lookup(&dirs, "text/plain", "en").as_deref(),
            Some("Plain text document")
        );
        assert_eq!(
            lookup(&dirs, "text/x-plain", "en").as_deref(),
            Some("Plain text document")
        );
        assert_eq!(lookup(&dirs, "text/x-rust", "en").as_deref(), Some("Rust source code"));
        assert_eq!(lookup(&dirs, "text/x-none", "en"), None);
        assert_eq!(lookup(&dirs, "../../etc/passwd", "en"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
