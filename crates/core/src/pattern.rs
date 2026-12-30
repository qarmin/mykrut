//! Shell-style name patterns for "select items matching": `*`, `?` and `[...]` classes, several patterns separated
//! by `;`, matched case-insensitively against a file name.

const SEPARATOR: char = ';';

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Any,
    One,
    Class { negated: bool, ranges: Vec<(char, char)> },
    Literal(char),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Glob {
    tokens: Vec<Token>,
}

/// One or more globs; a name matches when any of them matches the whole name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamePattern {
    globs: Vec<Glob>,
}

impl NamePattern {
    /// `None` when `text` holds no pattern (empty or only separators and spaces).
    pub fn parse(text: &str) -> Option<Self> {
        let globs: Vec<Glob> = text
            .split(SEPARATOR)
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(Glob::parse)
            .collect();
        (!globs.is_empty()).then_some(Self { globs })
    }

    pub fn matches(&self, name: &str) -> bool {
        let name: Vec<char> = name.chars().flat_map(char::to_lowercase).collect();
        self.globs.iter().any(|glob| glob.matches(&name))
    }
}

impl Glob {
    fn parse(text: &str) -> Self {
        let chars: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
        let mut tokens = Vec::new();
        let mut i = 0;
        while let Some(&c) = chars.get(i) {
            i += 1;
            match c {
                '*' => {
                    if tokens.last() != Some(&Token::Any) {
                        tokens.push(Token::Any);
                    }
                }
                '?' => tokens.push(Token::One),
                '[' => match parse_class(&chars, i) {
                    Some((token, next)) => {
                        tokens.push(token);
                        i = next;
                    }
                    None => tokens.push(Token::Literal('[')),
                },
                other => tokens.push(Token::Literal(other)),
            }
        }
        Self { tokens }
    }

    /// Iterative wildcard matching with one backtrack point per `*`: linear in practice, no recursion.
    fn matches(&self, name: &[char]) -> bool {
        let (mut t, mut n) = (0, 0);
        let mut star: Option<(usize, usize)> = None;
        while n < name.len() {
            let token = self.tokens.get(t);
            let c = name.get(n).copied();
            match (token, c) {
                (Some(Token::Any), _) => {
                    star = Some((t, n));
                    t += 1;
                }
                (Some(token), Some(c)) if token.accepts(c) => {
                    t += 1;
                    n += 1;
                }
                _ => match star {
                    Some((st, sn)) => {
                        t = st + 1;
                        n = sn + 1;
                        star = Some((st, sn + 1));
                    }
                    None => return false,
                },
            }
        }
        self.tokens
            .get(t..)
            .is_some_and(|rest| rest.iter().all(|tok| *tok == Token::Any))
    }
}

impl Token {
    fn accepts(&self, c: char) -> bool {
        match self {
            Self::Any | Self::One => true,
            Self::Literal(l) => *l == c,
            Self::Class { negated, ranges } => ranges.iter().any(|&(lo, hi)| (lo..=hi).contains(&c)) != *negated,
        }
    }
}

/// Parses a class whose `[` was at `start - 1`; `None` when it is not closed, so the `[` is taken literally.
fn parse_class(chars: &[char], start: usize) -> Option<(Token, usize)> {
    let mut i = start;
    let negated = matches!(chars.get(i), Some('!' | '^'));
    if negated {
        i += 1;
    }
    let mut ranges = Vec::new();
    let first = i;
    loop {
        let c = *chars.get(i)?;
        if c == ']' && i > first {
            return Some((Token::Class { negated, ranges }, i + 1));
        }
        match (chars.get(i + 1), chars.get(i + 2)) {
            (Some('-'), Some(&hi)) if hi != ']' => {
                ranges.push((c.min(hi), c.max(hi)));
                i += 3;
            }
            _ => {
                ranges.push((c, c));
                i += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pattern: &str, name: &str) -> bool {
        NamePattern::parse(pattern).unwrap().matches(name)
    }

    #[test]
    fn stars_and_question_marks() {
        assert!(m("*.jpg", "photo.jpg"));
        assert!(m("*.jpg", ".jpg"));
        assert!(!m("*.jpg", "photo.jpeg"));
        assert!(m("img_??.png", "img_07.png"));
        assert!(!m("img_??.png", "img_7.png"));
        assert!(m("*a*b*c*", "xxaxxbxxcxx"));
        assert!(!m("*a*b*c*", "xxcxxbxxaxx"));
        assert!(m("**", ""));
        assert!(m("report", "report"));
        assert!(!m("report", "report.txt"));
    }

    #[test]
    fn case_is_ignored() {
        assert!(m("*.JPG", "photo.jpg"));
        assert!(m("*.jpg", "PHOTO.JPG"));
        assert!(m("zażółć*", "ZAŻÓŁĆ gęślą.txt"));
    }

    #[test]
    fn classes_ranges_and_negation() {
        assert!(m("file_[0-4].txt", "file_3.txt"));
        assert!(!m("file_[0-4].txt", "file_7.txt"));
        assert!(m("file_[!0-4].txt", "file_7.txt"));
        assert!(m("[]]x", "]x"));
        assert!(m("a[b", "a[b"), "an unclosed class is a literal bracket");
        assert!(m("x[a-]", "x-"));
    }

    #[test]
    fn several_patterns_separated_by_semicolons() {
        let pattern = NamePattern::parse("*.jpg; *.png ;").unwrap();
        assert!(pattern.matches("a.png"));
        assert!(pattern.matches("b.jpg"));
        assert!(!pattern.matches("c.gif"));
        assert_eq!(NamePattern::parse(" ; ;"), None);
        assert_eq!(NamePattern::parse(""), None);
    }

    #[test]
    fn a_long_name_with_many_stars_stays_fast() {
        let name = "a".repeat(10_000);
        assert!(!m("*a*a*a*a*a*a*a*a*b", &name));
    }
}
