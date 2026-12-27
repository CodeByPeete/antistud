use ldraw::{Change, Document, Edit, Kind};
use serde::{Deserialize, Serialize};

/// Who makes parts, for the header of new ones.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Author {
    /// The real name.
    pub name: String,
    /// The name at LDraw.org.
    pub user: String,
    /// The line that says what others may do with a part.
    pub licence: String,
}

/// The usual lines about what others may do with a part, the best one first.
pub const LICENCES: [&str; 5] = [
    "0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt",
    "0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt",
    "0 !LICENSE Licensed under CC BY 2.0 and CC BY 4.0 : see CAreadme.txt",
    "0 !LICENSE Redistributable under CCAL version 2.0 : see CAreadme.txt",
    "0 !LICENSE Not redistributable : see NonCAreadme.txt",
];

impl Default for Author {
    fn default() -> Self {
        Self { name: String::new(), user: String::new(), licence: LICENCES[0].to_owned() }
    }
}

impl Author {
    /// The first lines of a new file. A title of a subpart gets the `~` that keeps it out of lists of parts.
    pub(super) fn header(&self, kind: Kind, name: &str, title: &str) -> Vec<String> {
        let mark = if kind == Kind::Subpart && !title.starts_with('~') { "~" } else { "" };
        let user = if self.user.is_empty() { String::new() } else { format!(" [{}]", self.user) };
        let licence = if self.licence.trim().is_empty() { LICENCES[0] } else { self.licence.trim() };
        vec![
            format!("0 {mark}{title}"),
            format!("0 Name: {}{name}", kind.prefix()),
            format!("0 Author: {}{user}", self.name),
            format!("0 !LDRAW_ORG {}", kind.header()),
            licence.to_owned(),
            String::new(),
        ]
    }
}

/// A part with nothing but its header.
pub fn new_part(author: &Author, kind: Kind, name: &str, title: &str) -> Document {
    let mut lines = author.header(kind, name, title);
    lines.extend(["0 BFC CERTIFY CCW", "", ""].map(str::to_owned));
    Document::parse(&lines.join("\r\n"))
}

/// How far the header reaches at most.
const HEADER: usize = 10;

/// Lets the header of a part say its new name and what it is now.
pub fn renamed(document: &Document, kind: Kind, name: &str) -> Edit {
    if document.len() < 2 {
        return Edit::default();
    }
    let new = |text: &str| -> Option<String> {
        let words: Vec<&str> = text.split_ascii_whitespace().take(2).collect();
        match words[..] {
            ["0", "Name:"] => Some(format!("0 Name: {}{name}", kind.prefix())),
            ["0", "!LDRAW_ORG"] if text.contains("Flexible_Section") && kind == Kind::Part => {
                Some("0 !LDRAW_ORG Unofficial_Part Flexible_Section".into())
            }
            ["0", "!LDRAW_ORG"] if kind == Kind::Part && Kind::of_header(text) == Some(Kind::Part) => None,
            ["0", "!LDRAW_ORG"] => Some(format!("0 !LDRAW_ORG {}", kind.header())),
            _ => None,
        }
    };
    let lines = document.lines().take(HEADER);
    lines.filter_map(|line| Some(Change::Replace(line.id(), new(line.text())?))).collect()
}
