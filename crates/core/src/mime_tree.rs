//! What kinds a type belongs to, from the shared-mime-info database (`mime/subclasses`, `mime/aliases`): an editor
//! that declares `text/plain` opens Python files too.

use std::{collections::HashMap, sync::OnceLock};

use crate::mime_db::data_dirs;

const PLAIN_TEXT: &str = "text/plain";
const TEXT_PREFIX: &str = "text/";
/// Every file is one, so it tells nothing about who can open it.
const ANYTHING: &str = "application/octet-stream";

#[derive(Default)]
struct Tree {
    parents: HashMap<String, Vec<String>>,
    aliases: HashMap<String, String>,
}

static TREE: OnceLock<Tree> = OnceLock::new();

fn tree() -> &'static Tree {
    TREE.get_or_init(|| {
        let mut tree = Tree::default();
        for dir in data_dirs() {
            let read = |name: &str| std::fs::read_to_string(dir.join("mime").join(name)).unwrap_or_default();
            tree.add(&read("subclasses"), &read("aliases"));
        }
        tree
    })
}

/// `mime` and the types it is a kind of, the nearest first.
pub fn lineage(mime: &str) -> Vec<String> {
    tree().lineage(mime)
}

/// The name in use now of a type that has several.
pub fn canonical(mime: &str) -> &str {
    tree().canonical(mime)
}

fn pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| line.trim().split_once(' '))
}

impl Tree {
    fn add(&mut self, subclasses: &str, aliases: &str) {
        for (child, parent) in pairs(subclasses) {
            let parents = self.parents.entry(child.to_owned()).or_default();
            if !parents.iter().any(|p| p == parent) {
                parents.push(parent.to_owned());
            }
        }
        for (alias, name) in pairs(aliases) {
            self.aliases.entry(alias.to_owned()).or_insert_with(|| name.to_owned());
        }
    }

    fn canonical<'a>(&'a self, mime: &'a str) -> &'a str {
        self.aliases.get(mime).map_or(mime, String::as_str)
    }

    fn lineage(&self, mime: &str) -> Vec<String> {
        let mut line = vec![self.canonical(mime).to_owned()];
        let mut at = 0;
        while let Some(kind) = line.get(at).cloned() {
            let parents = self.parents.get(&kind).into_iter().flatten().map(String::as_str);
            let text = kind.starts_with(TEXT_PREFIX).then_some(PLAIN_TEXT);
            for parent in parents.chain(text) {
                if parent != ANYTHING && !line.iter().any(|known| known == parent) {
                    line.push(parent.to_owned());
                }
            }
            at += 1;
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_leads_to_the_types_it_is_a_kind_of() {
        let mut tree = Tree::default();
        tree.add(
            "text/x-python3 text/x-python\ntext/x-python application/x-executable\napplication/toml text/plain\n\
             application/x-odd application/octet-stream\na/loop a/loop2\na/loop2 a/loop\n",
            "text/x-toml application/toml\n",
        );
        assert_eq!(
            tree.lineage("text/x-python3"),
            [
                "text/x-python3",
                "text/x-python",
                "text/plain",
                "application/x-executable"
            ]
        );
        assert_eq!(tree.lineage("text/x-toml"), ["application/toml", "text/plain"]);
        assert_eq!(tree.lineage("application/x-odd"), ["application/x-odd"]);
        assert_eq!(tree.lineage("a/loop"), ["a/loop", "a/loop2"]);
        assert_eq!(tree.lineage("text/plain"), ["text/plain"]);
    }
}
