use std::collections::BTreeSet;
use std::sync::Arc;

use decimal::Decimal;
use mesh::Placement;

use crate::flatten::{Context, DEEPEST};
use crate::library::Found;
use crate::meaning::{Meaning, Reference, Shape, ShapeKind, tidy};
use crate::outline::{Audience, Drawn, Item, Outline};
use crate::parse;
use crate::repair::in_place_of;
use crate::solid::{Form, Solid};
use crate::texture::TextureLine;
use crate::words::with_words;
use crate::{Change, Colour, Definition, Document, Edit, FileKey, Library, Line, LineId};

/// How the content of a file replaces a reference to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inlining {
    /// Between two remarks that name the file, with the remarks of the file.
    WithRemarks,
    /// Only what is drawn.
    Plain,
    /// Only what is drawn, and the files in the file too, down to the last.
    Deep,
    /// Between commands that keep the reference, so that [`restore`] can bring it back.
    Linked,
}

const LINK: &str = "0 !LPE INLINE ";
const LINK_END: &str = "0 !LPE INLINE_END";
/// Stands in front of a linked file that is turned inside out.
const LINKED_INVERSION: &str = "0 // 0 BFC INVERTNEXT";

/// The Edit that puts the content of files where some lines refer to them. It looks the same afterwards. References to
/// files that are missing or not loaded stay.
pub fn inline(
    document: &Document,
    file: Option<&FileKey>,
    library: &Library,
    lines: &BTreeSet<LineId>,
    how: Inlining,
) -> Edit {
    let outline = Outline::new(document);
    let mut writer =
        Writer { library, how, free: free_number(document), path: file.iter().map(|file| file.path.clone()).collect() };
    let mut edit = Edit::default();
    for item in outline.items.iter().filter(|item| lines.contains(&item.line)) {
        let Some(line) = document.line_at(item.position) else { continue };
        let Meaning::Reference(reference) = line.meaning() else { continue };
        let Some((definition, path)) = writer.enter(reference) else { continue };
        let outside = Outside {
            context: Context::OUTERMOST.below(reference, item.inverted, item.clipped),
            is_inverted: item.inverted,
            clockwise: item.clockwise,
            has_texture: item.texture.is_some(),
        };
        let mut texts = Vec::new();
        writer.write(&definition, &outside, &mut texts);
        writer.path.truncate(path);
        let link = line.text().split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        let (start, end) = match how {
            Inlining::WithRemarks => {
                (Some(format!("0 // Inlined: {link}")), Some(format!("0 // Inlined end: {}", reference.name)))
            }
            Inlining::Linked => (Some(format!("{LINK}{link}")), Some(LINK_END.to_owned())),
            Inlining::Plain | Inlining::Deep => (None, None),
        };
        // The line that turned the reference inside out has done its work.
        if item.inverted
            && let Some(before) = before(document, item.position)
        {
            edit.changes.push(match how {
                Inlining::Linked => Change::Replace(before.id(), LINKED_INVERSION.to_owned()),
                _ => Change::Remove(before.id()),
            });
        }
        let texts = start.into_iter().chain(texts).chain(end).collect();
        edit.changes.extend(in_place_of(line.id(), texts).changes);
    }
    edit
}

/// The Edit that brings back the references of linked files that some lines belong to.
pub fn restore(document: &Document, lines: &BTreeSet<LineId>) -> Edit {
    let (mut open, mut wanted) = (Vec::new(), Vec::new());
    for (position, line) in document.lines().enumerate() {
        if let Some(link) = line.text().trim().strip_prefix(LINK) {
            let is_whole =
                matches!(Document::parse(link).line_at(0).map(|line| line.meaning()), Some(Meaning::Reference(_)));
            open.push((position, is_whole.then(|| link.to_owned()), lines.contains(&line.id())));
            continue;
        }
        if let Some((_, _, is_wanted)) = open.last_mut() {
            *is_wanted |= lines.contains(&line.id());
        }
        if line.text().trim() == LINK_END
            && let Some((start, Some(link), true)) = open.pop()
        {
            // What is inside of it goes away with it.
            wanted.retain(|(other, _, _)| *other < start);
            wanted.push((start, position, link));
        }
    }
    let mut edit = Edit::default();
    for (start, end, link) in wanted {
        if let Some(before) = before(document, start).filter(|line| line.text().trim() == LINKED_INVERSION) {
            edit.changes.push(Change::Replace(before.id(), "0 BFC INVERTNEXT".to_owned()));
        }
        edit.changes.extend(document.splice(start..end + 1, &[&link]).changes);
    }
    edit
}

/// The last line with text in front of a position.
fn before(document: &Document, position: usize) -> Option<&Arc<Line>> {
    (0..position).rev().filter_map(|at| document.line_at(at)).find(|line| *line.meaning() != Meaning::Blank)
}

/// A number that no name of a solid in the part ends with.
fn free_number(document: &Document) -> usize {
    let names = document.lines().filter_map(|line| match line.meaning() {
        Meaning::Solid(solid) => solid.name().and_then(|name| name.rsplit_once('-')?.1.parse::<usize>().ok()),
        _ => None,
    });
    names.max().map_or(1, |number| number.saturating_add(1))
}

/// What the part says about the place where a file goes.
struct Outside {
    context: Context,
    /// Whether a line turns the file inside out. A mirroring matrix doesn't count.
    is_inverted: bool,
    /// Which way corners go around the front there.
    clockwise: Option<bool>,
    has_texture: bool,
}

struct Writer<'a> {
    library: &'a Library,
    how: Inlining,
    /// Marks the solids of the next file.
    free: usize,
    path: Vec<Arc<str>>,
}

impl Writer<'_> {
    /// Finds a file to inline. Gives the length of the path before it.
    fn enter(&mut self, reference: &Reference) -> Option<(Arc<Definition>, usize)> {
        let Found::Here(file, definition) = self.library.find(&reference.name) else { return None };
        if self.path.contains(&file.path) || self.path.len() >= DEEPEST {
            return None;
        }
        self.path.push(file.path);
        Some((definition, self.path.len() - 1))
    }

    /// Writes the lines of a file as they are seen from outside.
    fn write(&mut self, definition: &Definition, outside: &Outside, texts: &mut Vec<String>) {
        let mut items = definition.outline().items.iter().peekable();
        let mut is_clipped = outside.context.clipped;
        let with_remarks = matches!(self.how, Inlining::WithRemarks | Inlining::Linked);
        let number = self.free;
        self.free += 1;
        for (position, line) in definition.document().lines().enumerate() {
            if let Some(item) = items.next_if(|item| item.position == position) {
                self.draw(line.meaning(), item, outside, &mut is_clipped, texts);
                continue;
            }
            match line.meaning() {
                Meaning::Texture(_) | Meaning::Step if outside.has_texture => {}
                Meaning::Texture(command) => texts.push(moved_texture(command, line.text(), outside)),
                Meaning::Step | Meaning::PictureData(_) | Meaning::Textured(_) => texts.push(line.text().to_owned()),
                Meaning::Solid(solid) => self.solid(solid, number, outside, texts),
                Meaning::Blank if with_remarks => texts.push(String::new()),
                Meaning::Comment | Meaning::Facing(_) | Meaning::Faulty(_) if with_remarks => {
                    let words = line.text().trim();
                    let is_remark = words.split_ascii_whitespace().nth(1).is_some_and(|word| word == "//");
                    texts.push(if is_remark { words.to_owned() } else { format!("0 // {words}") });
                }
                // Values stand for constants already, and pictures to draw over don't belong to the content.
                _ => {}
            }
        }
        if is_clipped != outside.context.clipped {
            texts.push(clipping(outside.context.clipped));
        }
    }

    fn draw(
        &mut self,
        meaning: &Meaning,
        item: &Item,
        outside: &Outside,
        is_clipped: &mut bool,
        texts: &mut Vec<String>,
    ) {
        let is_textured = matches!(meaning, Meaning::Textured(_));
        if is_textured && outside.has_texture {
            return;
        }
        // Lines for programs with pictures say so.
        let prefix = if is_textured && item.audience == Audience::WithTextures { "0 !: " } else { "" };
        let mut clip = |wanted: bool, texts: &mut Vec<String>| {
            if outside.clockwise.is_some() && *is_clipped != (wanted && outside.context.clipped) {
                *is_clipped = !*is_clipped;
                texts.push(clipping(*is_clipped));
            }
        };
        match Drawn::of(meaning) {
            Some(Drawn::Shape(shape)) if !matches!(shape.kind(), ShapeKind::Distance | ShapeKind::Protractor) => {
                let is_surface = matches!(shape.kind(), ShapeKind::Triangle | ShapeKind::Quad);
                if is_surface {
                    clip(item.clipped && item.clockwise.is_some(), texts);
                }
                texts.push(format!("{prefix}{}", self.shape(shape, item, outside, is_surface)));
            }
            Some(Drawn::Reference(reference)) => {
                clip(item.clipped, texts);
                let is_inverted = outside.is_inverted ^ item.inverted;
                if self.how == Inlining::Deep
                    && !is_textured
                    && let Some((definition, path)) = self.enter(reference)
                {
                    let inside = Outside {
                        context: outside.context.below(reference, item.inverted, item.clipped),
                        is_inverted,
                        clockwise: outside.clockwise,
                        has_texture: outside.has_texture || item.texture.is_some(),
                    };
                    self.write(&definition, &inside, texts);
                    self.path.truncate(path);
                    return;
                }
                if is_inverted {
                    texts.push("0 BFC INVERTNEXT".to_owned());
                }
                let mut reference = reference.clone();
                reference.placement = outside.context.placement * reference.placement;
                reference.placement.offset = reference.placement.offset.map(tidy);
                reference.colour = outside.context.colour_of(reference.colour);
                texts.push(format!("{prefix}{reference}"));
            }
            _ => {}
        }
    }

    fn shape(&self, shape: &Shape, item: &Item, outside: &Outside, is_surface: bool) -> Shape {
        let mut shape = shape.clone().map(|point| (outside.context.placement * point).map(tidy));
        shape.colour = outside.context.colour_of(shape.colour);
        let is_clockwise = item.clockwise.map(|clockwise| clockwise ^ outside.context.inverted);
        let is_wrong = is_clockwise.is_some_and(|is| is != outside.clockwise.unwrap_or_default());
        if is_surface && is_wrong { shape.flipped() } else { shape }
    }

    /// Bodies get names of their own, and their place.
    fn solid(&mut self, solid: &Solid, number: usize, outside: &Outside, texts: &mut Vec<String>) {
        let own = |name: &str| format!("{name}-{number}");
        let place = outside.context.placement;
        // Around something that is placed already.
        let around = |inner: Placement<Decimal>| place.inverse().map_or(inner, |back| place * inner * back);
        let moved = match solid {
            Solid::Body { form, name, colour, placement } => {
                // The lines that these are made of are moved themselves.
                let is_made_of_lines = matches!(form, Form::Mesh | Form::Extrusion);
                let placement = if is_made_of_lines { around(*placement) } else { place * *placement };
                Solid::Body { form: *form, name: own(name), colour: *colour, placement }
            }
            Solid::Copy { source, name, colour, placement } => {
                Solid::Copy { source: own(source), name: own(name), colour: *colour, placement: around(*placement) }
            }
            Solid::Combine { operation, sources: [a, b], name } => {
                Solid::Combine { operation: *operation, sources: [own(a), own(b)], name: own(name) }
            }
            Solid::Compile(name) if outside.context.colour == Colour::MAIN => Solid::Compile(own(name)),
            Solid::Compile(name) => {
                let coloured = format!("{}-coloured", own(name));
                let copy = Solid::Copy {
                    source: own(name),
                    name: coloured.clone(),
                    colour: outside.context.colour,
                    placement: Placement::IDENTITY,
                };
                texts.push(copy.to_string());
                Solid::Compile(coloured)
            }
            Solid::Setting(setting) => Solid::Setting(*setting),
        };
        texts.push(moved.to_string());
    }
}

fn clipping(is_on: bool) -> String {
    if is_on { "0 BFC CLIP" } else { "0 BFC NOCLIP" }.to_owned()
}

/// A texture command with its three points moved.
fn moved_texture(command: &TextureLine, line: &str, outside: &Outside) -> String {
    const POINTS: std::ops::Range<usize> = 4..13;
    let words: Vec<&str> = line.split_ascii_whitespace().collect();
    let points = words.get(POINTS).and_then(|words| parse::points(words, |word| word.parse().ok()));
    let (TextureLine::Start(_) | TextureLine::Next(_), Some(points)) = (command, points) else {
        return line.to_owned();
    };
    let moved: Vec<_> = points.into_iter().map(|point| (outside.context.placement * point).map(tidy)).collect();
    with_words(line, |at, _| {
        POINTS.contains(&at).then(|| moved[(at - POINTS.start) / 3][(at - POINTS.start) % 3].to_string())
    })
}
