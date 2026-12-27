use serde::{Deserialize, Serialize};

use crate::check::Subject;
use crate::issue::{Detail, Issue, IssueKind};
use crate::meaning::{Facing, Meaning};
use crate::{Change, Document, Edit, FileKey, Layer, LineId, Place};

/// The licences of the library, first the usual one. The last two are for old parts only.
pub const LICENCES: [&str; 5] = [
    "Licensed under CC BY 4.0 : see CAreadme.txt",
    "Licensed under CC BY 2.0 and CC BY 4.0 : see CAreadme.txt",
    "Marked with CC0 1.0 : see CAreadme.txt",
    "Redistributable under CCAL version 2.0 : see CAreadme.txt",
    "Not redistributable : see NonCAreadme.txt",
];

/// The categories that the library accepts for new parts.
pub const CATEGORIES: [&str; 99] = [
    "Animal",
    "Antenna",
    "Arch",
    "Arm",
    "Bar",
    "Baseplate",
    "Belville",
    "Boat",
    "Bracket",
    "Brick",
    "Car",
    "Clikits",
    "Cockpit",
    "Cone",
    "Constraction",
    "Constraction Accessory",
    "Container",
    "Conveyor",
    "Crane",
    "Cylinder",
    "Dish",
    "Door",
    "Duplo",
    "Electric",
    "Exhaust",
    "Fence",
    "Figure",
    "Figure Accessory",
    "Flag",
    "Flexible",
    "Freestyle",
    "Garage",
    "Glass",
    "Helper",
    "Hinge",
    "Homemaker",
    "Hose",
    "Ladder",
    "Magnet",
    "Minifig Accessory",
    "Minifig Arm",
    "Minifig Assembly",
    "Minifig Body",
    "Minifig Footwear",
    "Minifig Hand",
    "Minifig Head",
    "Minifig Headwear",
    "Minifig Hips",
    "Minifig Hipwear",
    "Minifig Leg",
    "Minifig Lower",
    "Minifig Neckwear",
    "Minifig Torso",
    "Minifig Upper",
    "Modulex",
    "Monorail",
    "Moved",
    "Mursten",
    "Obsolete",
    "Panel",
    "Plane",
    "Plant",
    "Plate",
    "Platform",
    "Propeller",
    "Quatro",
    "Rack",
    "Roadsign",
    "Rock",
    "Scala",
    "Screw",
    "Sheet Cardboard",
    "Sheet Fabric",
    "Sheet Plastic",
    "Slope",
    "Sphere",
    "Staircase",
    "Sticker",
    "Sticker Shortcut",
    "String",
    "Support",
    "Tail",
    "Tap",
    "Technic",
    "Tile",
    "Tipper",
    "Tractor",
    "Trailer",
    "Train",
    "Turntable",
    "Tyre",
    "Vehicle",
    "Wedge",
    "Wheel",
    "Winch",
    "Window",
    "Windscreen",
    "Wing",
    "Znap",
];

/// One kind of line in the header of a part, in the order the library wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HeaderField {
    /// What the part is.
    Title,
    /// The name of its file.
    Name,
    /// Who made it.
    Author,
    /// What kind of file it is.
    Kind,
    /// Who may use it.
    Licence,
    /// How to use it.
    Help,
    /// Which way corners go around the front.
    Facing,
    /// Where to find it.
    Category,
    /// More words to find it by.
    Keywords,
    /// Options for old programs.
    CommandLine,
    /// From where it looks best.
    Preview,
    /// Who changed what.
    History,
    /// Remarks.
    Comment,
}

impl HeaderField {
    /// All of them in their order.
    pub const ALL: [Self; 13] = [
        Self::Title,
        Self::Name,
        Self::Author,
        Self::Kind,
        Self::Licence,
        Self::Help,
        Self::Facing,
        Self::Category,
        Self::Keywords,
        Self::CommandLine,
        Self::Preview,
        Self::History,
        Self::Comment,
    ];

    /// How its lines begin.
    pub const fn start(self) -> &'static str {
        match self {
            Self::Title => "0",
            Self::Name => "0 Name:",
            Self::Author => "0 Author:",
            Self::Kind => "0 !LDRAW_ORG",
            Self::Licence => "0 !LICENSE",
            Self::Help => "0 !HELP",
            Self::Facing => "0 BFC",
            Self::Category => "0 !CATEGORY",
            Self::Keywords => "0 !KEYWORDS",
            Self::CommandLine => "0 !CMDLINE",
            Self::Preview => "0 !PREVIEW",
            Self::History => "0 !HISTORY",
            Self::Comment => "0 //",
        }
    }

    /// What people call it.
    pub const fn words(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Name => "file name",
            Self::Author => "author",
            Self::Kind => "kind of file",
            Self::Licence => "licence",
            Self::Help => "help",
            Self::Facing => "direction of the corners",
            Self::Category => "category",
            Self::Keywords => "keyword line",
            Self::CommandLine => "command line",
            Self::Preview => "preview",
            Self::History => "history",
            Self::Comment => "remark",
        }
    }

    const fn is_needed(self) -> bool {
        matches!(self, Self::Title | Self::Name | Self::Author | Self::Kind | Self::Licence | Self::Facing)
    }

    /// Whether there may be several lines of it.
    pub const fn repeats(self) -> bool {
        matches!(self, Self::Help | Self::Keywords | Self::History | Self::Comment)
    }

    /// Lines of the same block have no empty line between them.
    const fn block(self) -> u8 {
        match self {
            Self::Title | Self::Name | Self::Author | Self::Kind | Self::Licence => 0,
            Self::Help => 1,
            Self::Facing => 2,
            Self::Category | Self::Keywords | Self::CommandLine | Self::Preview => 3,
            Self::History => 4,
            Self::Comment => 5,
        }
    }

    /// The line that says this.
    pub fn line(self, value: &str) -> String {
        format!("{} {}", self.start(), value.trim()).trim_end().to_owned()
    }
}

/// One line of a header.
#[derive(Clone, Debug)]
struct Entry {
    /// Nothing if it isn't part of a header.
    field: Option<HeaderField>,
    line: LineId,
    position: usize,
    value: String,
}

/// The lines at the top of a part that tell about it: all up to the first that draws something.
#[derive(Clone, Debug, Default)]
pub struct Header(Vec<Entry>);

impl Header {
    /// Finds the header.
    pub fn read(document: &Document) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        for (position, line) in document.lines().enumerate() {
            let words = line.text().split_ascii_whitespace().collect::<Vec<_>>();
            let field = match line.meaning() {
                Meaning::Blank | Meaning::InvertNext | Meaning::Facing(Facing { certified: None, .. }) => continue,
                Meaning::Facing(_) => Some(HeaderField::Facing),
                Meaning::Comment if matches!(words.get(1), Some(&"!LPE" | &"!COLOUR")) => continue,
                Meaning::Comment if words.len() == 1 && !entries.is_empty() => continue,
                Meaning::Comment => field(&words, entries.is_empty()),
                _ => break,
            };
            let skipped = field.map_or(1, |field| field.start().split(' ').count());
            entries.push(Entry {
                field,
                line: line.id(),
                position,
                value: words[skipped.min(words.len())..].join(" "),
            });
        }
        // The title keeps its spaces, which line up sizes.
        if let Some(Entry { field: Some(HeaderField::Title), position, value, .. }) = entries.first_mut()
            && let Some(line) = document.line_at(*position)
        {
            *value = line.text().trim_start().strip_prefix('0').unwrap_or_default().trim().to_owned();
        }
        Self(entries)
    }

    /// What the lines of a field say.
    pub fn values(&self, field: HeaderField) -> impl Iterator<Item = &str> {
        self.entries(field).map(|entry| &*entry.value)
    }

    fn entries(&self, field: HeaderField) -> impl Iterator<Item = &Entry> {
        self.0.iter().filter(move |entry| entry.field == Some(field))
    }

    /// The Edit that lets a field say something else. New lines go to their place in the header; without values, the
    /// lines go away.
    pub fn set(&self, document: &Document, field: HeaderField, values: &[String]) -> Edit {
        let old: Vec<LineId> = self.entries(field).map(|entry| entry.line).collect();
        let replaced = old.iter().zip(values).map(|(line, value)| Change::Replace(*line, field.line(value)));
        let removed = old.iter().skip(values.len()).map(|line| Change::Remove(*line));
        let mut changes: Vec<Change> = replaced.chain(removed).collect();
        if values.len() > old.len() {
            let mut texts: Vec<String> = values[old.len()..].iter().map(|value| field.line(value)).collect();
            let before = self.0.iter().rfind(|entry| entry.field.is_some_and(|other| other <= field));
            let place = before.map_or(Place::Start, |entry| Place::After(entry.line));
            let is_other = |other: Option<HeaderField>| other.is_none_or(|other| other.block() != field.block());
            if before.is_some_and(|entry| is_other(entry.field)) {
                texts.insert(0, String::new());
            }
            let next = before.map_or(0, |entry| entry.position + 1);
            let follows = self.0.iter().find(|entry| entry.position == next).map(|entry| is_other(entry.field));
            let is_text = document.line_at(next).is_some_and(|line| *line.meaning() != Meaning::Blank);
            if is_text && follows.unwrap_or(true) {
                texts.push(String::new());
            }
            changes.push(Change::Insert(place, texts));
        }
        Edit { changes }
    }

    /// The Edit that puts all lines of the header in their order. What isn't part of it stays behind it.
    pub(crate) fn in_order(&self, document: &Document) -> Edit {
        let (Some(first), Some(last)) = (self.0.first(), self.0.last()) else { return Edit::default() };
        let mut entries: Vec<&Entry> = self.0.iter().collect();
        entries.sort_by_key(|entry| {
            let date = if entry.field == Some(HeaderField::History) { date(&entry.value) } else { "" };
            (entry.field.is_none(), entry.field, date)
        });
        let range = first.position..last.position + 1;
        let mut texts: Vec<&str> = Vec::new();
        let mut block = None;
        for entry in entries {
            let own = entry.field.map(HeaderField::block);
            if block.is_some_and(|block| block != own) {
                texts.push("");
            }
            block = Some(own);
            texts.extend(document.line_at(entry.position).map(|line| line.text()));
        }
        // Lines in between that the header knows nothing of, such as further BFC lines.
        let is_known = |at: usize| self.0.iter().any(|entry| entry.position == at);
        let others = range.clone().filter(|at| !is_known(*at)).filter_map(|at| document.line_at(at));
        texts.extend(others.map(|line| line.text()).filter(|text| !text.trim().is_empty()));
        document.splice(range, &texts)
    }
}

/// Which line of the header a comment is. Only the first line can be the title.
fn field(words: &[&str], is_first: bool) -> Option<HeaderField> {
    let is_start = |field: &HeaderField| {
        let start = field.start().split(' ');
        start.clone().count() > 1 && start.eq(words.iter().take(2).copied())
    };
    if words.get(1) == Some(&"/") {
        return Some(HeaderField::Comment);
    }
    let known = HeaderField::ALL.into_iter().filter(|field| *field != HeaderField::Facing).find(is_start);
    known.or(is_first.then_some(HeaderField::Title))
}

fn date(history: &str) -> &str {
    history.split(' ').next().unwrap_or_default()
}

/// What kinds of files the library has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Base {
    Part,
    Subpart,
    Primitive,
    RoughPrimitive,
    FinePrimitive,
}

impl Base {
    const fn word(self) -> &'static str {
        match self {
            Self::Part => "Part",
            Self::Subpart => "Subpart",
            Self::Primitive => "Primitive",
            Self::RoughPrimitive => "8_Primitive",
            Self::FinePrimitive => "48_Primitive",
        }
    }

    /// The folder in front of its name.
    const fn folder(self) -> &'static str {
        match self {
            Self::Part | Self::Primitive => "",
            Self::Subpart => "s\\",
            Self::RoughPrimitive => "8\\",
            Self::FinePrimitive => "48\\",
        }
    }

    /// What the name of a file says about it.
    fn of_name(name: &str, file: Option<&FileKey>) -> Option<Self> {
        let name = name.to_lowercase().replace('/', "\\");
        let by_folder = [Self::Subpart, Self::RoughPrimitive, Self::FinePrimitive];
        if let Some(base) = by_folder.into_iter().find(|base| name.starts_with(base.folder())) {
            return Some(base);
        }
        if file.is_some_and(|file| file.path.starts_with("p/") || file.path.contains("/p/")) {
            return Some(Self::Primitive);
        }
        // 3001s01.dat
        let stem = name.strip_suffix(".dat")?;
        let number = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        let part = number.strip_suffix('s').filter(|_| stem.len() - number.len() > 1)?;
        (part.chars().count() > 1 && !part.ends_with('p')).then_some(Self::Subpart)
    }
}

/// The value of `0 !LDRAW_ORG`.
struct Kind {
    base: Base,
    is_unofficial: bool,
    is_released: bool,
}

impl Kind {
    fn read(value: &str) -> Option<Self> {
        let mut words = value.split(' ');
        let first = words.next()?;
        let word = first.strip_prefix("Unofficial_").unwrap_or(first);
        let base = match word {
            "Part" | "Shortcut" => Base::Part,
            "Subpart" => Base::Subpart,
            "Primitive" => Base::Primitive,
            "8_Primitive" => Base::RoughPrimitive,
            "48_Primitive" => Base::FinePrimitive,
            _ => return None,
        };
        let rest: Vec<&str> =
            words.skip_while(|word| matches!(*word, "Alias" | "Flexible_Section" | "Physical_Colour")).collect();
        let is_released = match rest[..] {
            [] => false,
            ["ORIGINAL"] | ["UPDATE", _] => true,
            _ => return None,
        };
        Some(Self { base, is_unofficial: word != first, is_released })
    }
}

fn is_author(value: &str) -> bool {
    match value.split_once('[') {
        None => !value.is_empty() && !value.contains(']'),
        Some((name, user)) => {
            (name.is_empty() || name.ends_with(' '))
                && user.strip_suffix(']').is_some_and(|user| !user.is_empty() && !user.contains(['[', ']']))
        }
    }
}

/// Whether the library accepts what a field says.
fn is_valid(field: HeaderField, value: &str) -> bool {
    match field {
        HeaderField::Title => !value.is_empty(),
        HeaderField::Name => value.len() > ".dat".len() && value.ends_with(".dat"),
        HeaderField::Author => is_author(value),
        HeaderField::Kind => Kind::read(value).is_some(),
        HeaderField::Licence => LICENCES.contains(&value),
        _ => true,
    }
}

/// Finds what is wrong with the header.
pub(crate) fn check(subject: &Subject<'_>) -> Vec<Issue> {
    let header = Header::read(subject.document);
    let mut issues = Vec::new();
    let mut add = |kind, line, detail| issues.push(Issue { kind, line, detail });
    for field in HeaderField::ALL.into_iter().filter(|field| field.is_needed()) {
        if header.entries(field).next().is_none() {
            add(IssueKind::Missing, None, Detail::Field(field));
        }
    }
    let mut last = None;
    for (at, entry) in header.0.iter().enumerate() {
        let line = Some(entry.line);
        let Some(field) = entry.field else {
            add(IssueKind::StrayLine, line, Detail::None);
            continue;
        };
        let has_same = header.0[..at].iter().any(|other| other.field == Some(field));
        let is_beside = at > 0 && header.0[at - 1].field == Some(field);
        if has_same && !field.repeats() {
            add(IssueKind::Double, line, Detail::Field(field));
        } else if has_same && !is_beside {
            add(IssueKind::Split, line, Detail::Field(field));
        } else if last.is_some_and(|last| field < last) {
            add(IssueKind::Misplaced, line, Detail::Field(field));
        }
        if !is_valid(field, &entry.value) {
            add(IssueKind::Invalid, line, Detail::Field(field));
        }
        if field == HeaderField::History && is_beside && date(&entry.value) < date(&header.0[at - 1].value) {
            add(IssueKind::HistoryOrder, line, Detail::None);
        }
        last = last.max(Some(field));
    }
    let Some(entry) = header.entries(HeaderField::Kind).next() else { return issues };
    let Some(kind) = Kind::read(&entry.value) else { return issues };
    if !kind.is_unofficial && subject.file.is_none_or(|file| file.layer != Layer::Official) {
        add(IssueKind::NotUnofficial, Some(entry.line), Detail::None);
    }
    if kind.is_unofficial && kind.is_released {
        add(IssueKind::ReleasedUnofficial, Some(entry.line), Detail::None);
    }
    let name = header.entries(HeaderField::Name).next();
    let named = Base::of_name(name.map_or(subject.name, |name| &name.value), subject.file);
    let fits = match named {
        None => matches!(kind.base, Base::Part | Base::Primitive),
        // Primitives of other sizes that everything uses are among the usual ones.
        Some(Base::Primitive) => !matches!(kind.base, Base::Part | Base::Subpart),
        Some(named) => named == kind.base,
    };
    if !fits {
        add(IssueKind::KindUnlikeName, Some(entry.line), Detail::None);
        if let Some(name) = name.filter(|_| named != Some(Base::Primitive)) {
            add(IssueKind::NameUnlikeKind, Some(name.line), Detail::None);
        }
    }
    if let Some(title) = header.entries(HeaderField::Title).next().filter(|_| kind.base == Base::Subpart)
        && (!title.value.starts_with('~') || title.value.starts_with("~~"))
    {
        add(IssueKind::Tilde, Some(title.line), Detail::None);
    }
    issues
}

/// The Edit that repairs something [`check`] found.
pub(crate) fn repair(issue: &Issue, subject: &Subject<'_>) -> Edit {
    let document = subject.document;
    let header = Header::read(document);
    let entry = header.0.iter().find(|entry| Some(entry.line) == issue.line);
    let value = |field| header.values(field).next().unwrap_or_default();
    let kind = || Kind::read(value(HeaderField::Kind)).map_or(Base::Part, |kind| kind.base);
    let set = |field, value: String| header.set(document, field, &[value]);
    match (issue.kind, &issue.detail) {
        (IssueKind::Missing | IssueKind::Invalid, Detail::Field(field)) => {
            let author = subject.author;
            let usual = match field {
                HeaderField::Name => {
                    let bare = subject.name.rsplit(['/', '\\']).next().unwrap_or_default();
                    let bare = bare.rsplit_once('.').map_or(bare, |(stem, _)| stem).to_lowercase();
                    format!("{}{}.dat", kind().folder(), if bare.is_empty() { "new" } else { &bare })
                }
                HeaderField::Author if author.name.is_empty() => "Your Name [your-name]".to_owned(),
                HeaderField::Author if author.user.is_empty() => author.name.clone(),
                HeaderField::Author => format!("{} [{}]", author.name, author.user),
                HeaderField::Kind => {
                    let named = Base::of_name(value(HeaderField::Name), subject.file).unwrap_or(Base::Part);
                    format!("Unofficial_{}", named.word())
                }
                HeaderField::Licence if author.licence.is_empty() => LICENCES[0].to_owned(),
                HeaderField::Licence => author.licence.clone(),
                HeaderField::Facing => "CERTIFY CCW".to_owned(),
                _ => "Title".to_owned(),
            };
            set(*field, usual)
        }
        (IssueKind::Double, _) => issue.line.map(Change::Remove).into_iter().collect(),
        (IssueKind::StrayLine, _) => entry
            .map(|entry| Change::Replace(entry.line, HeaderField::Comment.line(&entry.value)))
            .into_iter()
            .collect(),
        (IssueKind::NotUnofficial, _) => {
            let words = value(HeaderField::Kind).split(' ');
            let words = words.take_while(|word| !matches!(*word, "ORIGINAL" | "UPDATE"));
            set(HeaderField::Kind, format!("Unofficial_{}", words.collect::<Vec<_>>().join(" ")))
        }
        (IssueKind::ReleasedUnofficial, _) => {
            let words = value(HeaderField::Kind).split(' ');
            let words = words.take_while(|word| !matches!(*word, "ORIGINAL" | "UPDATE"));
            set(HeaderField::Kind, words.collect::<Vec<_>>().join(" "))
        }
        (IssueKind::KindUnlikeName, _) => {
            let old = value(HeaderField::Kind);
            let named = Base::of_name(value(HeaderField::Name), subject.file).unwrap_or(Base::Part);
            let (first, rest) = old.split_once(' ').unwrap_or((old, ""));
            let start = if first.starts_with("Unofficial_") { "Unofficial_" } else { "" };
            set(HeaderField::Kind, format!("{start}{} {rest}", named.word()))
        }
        (IssueKind::NameUnlikeKind, _) => {
            let bare = value(HeaderField::Name).rsplit(['/', '\\']).next().unwrap_or_default();
            set(HeaderField::Name, format!("{}{bare}", kind().folder()))
        }
        (IssueKind::Tilde, _) => {
            set(HeaderField::Title, format!("~{}", value(HeaderField::Title).trim_start_matches('~')))
        }
        (IssueKind::Misplaced | IssueKind::Split | IssueKind::HistoryOrder, _) => header.in_order(document),
        _ => Edit::default(),
    }
}
