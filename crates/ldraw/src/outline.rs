use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use crate::meaning::{Facing, Meaning, Reference, Shape};
use crate::texture::{Projection, TextureLine};
use crate::{Document, LineId};

/// What the lines of one file draw, each with what the lines before it say about it.
///
/// It depends on the file alone. What the use of a file adds (place, colour, turning inside out) is the business of
/// [`flatten`](crate::flatten()) and of whoever draws.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    /// Everything that is drawn, in the order of the lines.
    pub items: Vec<Item>,
    /// The pictures on surfaces, named by [`Item::texture`].
    pub textures: Vec<Arc<Projection>>,
    /// Pictures that are part of the file, by name: the text of their lines put together.
    pub pictures: HashMap<Box<str>, String>,
}

/// One thing that is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// The position of its line.
    pub position: usize,
    /// The name of its line.
    pub line: LineId,
    /// Whether corners go clockwise around the front. Nothing if the file doesn't say.
    pub clockwise: Option<bool>,
    /// Whether the back may be left out.
    pub clipped: bool,
    /// The line before it that turns this reference inside out, if one does.
    pub inverted: Option<LineId>,
    /// The line before it that puts a picture on this one alone, if one does.
    pub textured: Option<LineId>,
    /// The picture on it.
    pub texture: Option<usize>,
    /// Which programs should draw it.
    pub audience: Audience,
}

impl Item {
    /// The lines before it that only say something about this one, in their order. They mean something else without it.
    pub fn companions(&self) -> impl Iterator<Item = LineId> {
        self.textured.into_iter().chain(self.inverted)
    }
}

/// Which programs a line is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    /// All.
    Everyone,
    /// Those that show pictures on surfaces.
    WithTextures,
    /// Those that don't.
    WithoutTextures,
}

/// What a line that draws something is.
#[derive(Clone, Copy, Debug)]
pub enum Drawn<'a> {
    /// A shape.
    Shape(&'a Shape),
    /// Another file.
    Reference(&'a Reference),
}

impl<'a> Drawn<'a> {
    /// What this line draws, if anything.
    pub fn of(meaning: &'a Meaning) -> Option<Self> {
        match meaning {
            Meaning::Shape(shape) => Some(Self::Shape(shape)),
            Meaning::Reference(reference) => Some(Self::Reference(reference)),
            Meaning::Textured(inner) => Self::of(inner),
            _ => None,
        }
    }
}

impl Document {
    /// Every use of another file.
    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        self.lines().filter_map(|line| match Drawn::of(line.meaning())? {
            Drawn::Reference(reference) => Some(reference),
            Drawn::Shape(_) => None,
        })
    }
}

/// How far a texture command reaches.
#[derive(Clone, Copy)]
enum Reach {
    Nothing,
    Next { texture: usize, line: LineId },
    Block { texture: usize, fallback: bool },
}

impl Outline {
    /// Goes through a file once.
    pub fn new(document: &Document) -> Self {
        let mut outline = Self::default();
        let mut facing = Facing { certified: None, clipped: Some(true), clockwise: None };
        let (mut inverted, mut reach) = (None, Reach::Nothing);
        let mut picture: Option<&str> = None;
        for (position, line) in document.lines().enumerate() {
            let meaning = line.meaning();
            if let (Some(name), Meaning::Textured(_)) = (picture, meaning) {
                let data = line.text().split_once("!:").map_or("", |(_, data)| data).trim();
                outline.pictures.entry(name.into()).or_default().push_str(data);
                continue;
            }
            match meaning {
                Meaning::Blank => continue,
                Meaning::Facing(new) => {
                    match new.certified {
                        Some(false) => facing.clockwise = None,
                        _ => facing.clockwise = new.clockwise.or(facing.clockwise),
                    }
                    facing.clipped = new.clipped.or(facing.clipped);
                }
                Meaning::Texture(command) => reach = outline.reach(line.id(), command, reach),
                Meaning::Step => reach = Reach::Nothing,
                Meaning::PictureData(name) => {
                    outline.pictures.insert(name.clone(), String::new());
                }
                _ => {}
            }
            if Drawn::of(meaning).is_some() {
                let textured = matches!(meaning, Meaning::Textured(_));
                let (texture, audience) = match reach {
                    Reach::Nothing if textured => (None, Audience::WithTextures),
                    Reach::Nothing => (None, Audience::Everyone),
                    Reach::Block { fallback: true, .. } => (None, Audience::WithoutTextures),
                    Reach::Next { texture, .. } | Reach::Block { texture, .. } if textured => {
                        (Some(texture), Audience::WithTextures)
                    }
                    Reach::Next { texture, .. } | Reach::Block { texture, .. } => (Some(texture), Audience::Everyone),
                };
                outline.items.push(Item {
                    position,
                    line: line.id(),
                    clockwise: facing.clockwise,
                    clipped: facing.clipped == Some(true),
                    inverted: inverted.filter(|_| matches!(meaning, Meaning::Reference(_))),
                    textured: if let Reach::Next { line, .. } = reach { Some(line) } else { None },
                    texture,
                    audience,
                });
            }
            let statement = matches!(meaning, Meaning::Facing(_) | Meaning::InvertNext | Meaning::Texture(_));
            if matches!(reach, Reach::Next { .. }) && !statement {
                reach = Reach::Nothing;
            }
            inverted = matches!(meaning, Meaning::InvertNext).then(|| line.id());
            picture = if let Meaning::PictureData(name) = meaning { Some(name) } else { None };
        }
        outline
    }

    /// Some lines of a document, with their [`Item::companions`].
    pub fn accompanied(document: &Document, mut lines: BTreeSet<LineId>) -> BTreeSet<LineId> {
        let items = Self::new(document).items;
        let companions = items.iter().filter(|item| lines.contains(&item.line)).flat_map(Item::companions);
        let companions: Vec<_> = companions.collect();
        lines.extend(companions);
        lines
    }

    /// What a texture command does to the reach of the one before. Blocks don't nest.
    fn reach(&mut self, line: LineId, command: &TextureLine, reach: Reach) -> Reach {
        match (command, reach) {
            (TextureLine::Fallback, Reach::Block { texture, .. }) => Reach::Block { texture, fallback: true },
            (TextureLine::Start(_) | TextureLine::Next(_), Reach::Block { .. }) => reach,
            (TextureLine::End | TextureLine::Fallback, _) => Reach::Nothing,
            (TextureLine::Start(projection), _) => Reach::Block { texture: self.texture(projection), fallback: false },
            (TextureLine::Next(projection), _) => Reach::Next { texture: self.texture(projection), line },
        }
    }

    fn texture(&mut self, projection: &Projection) -> usize {
        self.textures.push(Arc::new(projection.clone()));
        self.textures.len() - 1
    }
}
