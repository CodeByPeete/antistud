use std::collections::BTreeSet;

use ldraw::{Author, Change, Colour, Document, Edit, Kind, LineId, Meaning, Place, Reference};
use mesh::Placement;

use super::header::header;

/// A piece of a part as a file of its own.
#[derive(Clone, Debug)]
pub struct Extracted {
    /// The new file.
    pub document: Document,
    /// Puts a reference to it in the place of the piece.
    pub edit: Edit,
}

/// Puts some lines of a part into a file of their own, together with the comments and commands before and between
/// them. Nothing if none of the lines exist.
pub fn extract(
    part: &Document,
    lines: &BTreeSet<LineId>,
    author: &Author,
    kind: Kind,
    name: &str,
) -> Option<Extracted> {
    let all: Vec<_> = part.lines().collect();
    let draws = |at: usize| ldraw::Drawn::of(all[at].meaning()).is_some();
    let chosen: BTreeSet<usize> = lines.iter().filter_map(|id| part.position(*id)).filter(|at| draws(*at)).collect();
    let (first, last) = (*chosen.first()?, *chosen.last()?);
    let is_note = |at: &usize| match all[*at].meaning() {
        Meaning::Blank | Meaning::InvertNext => true,
        Meaning::Comment => all[*at].text().split_ascii_whitespace().nth(1).is_some_and(|word| word.starts_with("//")),
        _ => false,
    };
    let start = (0..first).rev().take_while(is_note).last().unwrap_or(first);
    let mut taken = chosen.clone();
    taken.extend(start..first);
    // What stands behind a line belongs to it, up to the next one that draws.
    for at in chosen.iter().filter(|at| **at != last) {
        taken.extend((at + 1..last).take_while(|next| !draws(*next)));
    }
    // What turns a line inside out goes wherever that line goes.
    for at in (0..all.len()).filter(|at| matches!(all[*at].meaning(), Meaning::InvertNext)) {
        let next = (at + 1..all.len()).find(|next| !matches!(all[*next].meaning(), Meaning::Blank));
        match next.filter(|next| draws(*next)) {
            Some(next) if chosen.contains(&next) => drop(taken.insert(at)),
            Some(_) => drop(taken.remove(&at)),
            None => {}
        }
    }
    let facing = all.iter().find_map(|line| match line.meaning() {
        Meaning::Facing(facing) => facing.clockwise.filter(|_| facing.certified != Some(false)),
        _ => None,
    });
    let mut text = header(author, kind, name, "");
    text.push(match facing {
        Some(true) => "0 BFC CERTIFY CW".into(),
        Some(false) => "0 BFC CERTIFY CCW".into(),
        None => "0 BFC NOCERTIFY".into(),
    });
    text.push(String::new());
    let is_blank = |at: &&usize| all[**at].text().trim().is_empty();
    text.extend(taken.iter().skip_while(is_blank).map(|at| all[*at].text().to_owned()));
    text.push(String::new());

    let reference =
        Reference { colour: Colour::MAIN, placement: Placement::IDENTITY, name: format!("{}{name}", kind.prefix()) };
    let mut edit: Edit = taken.iter().map(|at| Change::Remove(all[*at].id())).collect();
    let before = start.checked_sub(1).map_or(Place::Start, |at| Place::After(all[at].id()));
    edit.changes.push(Change::Insert(before, vec![reference.to_string()]));
    Some(Extracted { document: Document::parse(&text.join("\r\n")), edit })
}

/// A block that `0 !LPE INLINE` opened.
struct Open {
    /// What it is made from. Nothing if that can't be read, here or in a block inside of it.
    reference: Option<Reference>,
    lines: Vec<String>,
    /// Whether it says that it is a basic form.
    is_form: bool,
}

/// Turns every block between `0 !LPE INLINE` and `0 !LPE INLINE_END` back into the file it was made from. Blocks may
/// be inside of others. The answer has the place in a library and the content of each; blocks whose first line can't
/// be used are left out together with those around them, and the numbers of these lines follow.
pub fn spread(part: &Document) -> (Vec<(String, Document)>, Vec<usize>) {
    let (mut files, mut wrong) = (Vec::new(), Vec::new());
    let mut open: Vec<Open> = Vec::new();
    let close = |open: &mut Vec<Open>, files: &mut Vec<(String, Document)>| {
        let Some(Open { reference: Some(reference), lines, is_form }) = open.pop() else { return };
        let name = reference.name.replace('\\', "/");
        let is_form = is_form || ["48/", "8/"].iter().any(|folder| name.starts_with(folder));
        let kind = if is_form { Kind::Primitive } else { Kind::Part };
        files.push((kind.path(&name), Document::parse(&lines.join("\r\n"))));
    };
    for (at, line) in part.lines().enumerate() {
        let words: Vec<&str> = line.text().split_ascii_whitespace().collect();
        match &words[..] {
            ["0", "!LPE", "INLINE", "1", rest @ ..] => {
                let line = Document::parse(&format!("1 {}", rest.join(" ")));
                let reference = line.references().next().cloned();
                if reference.is_none() {
                    wrong.push(at + 1);
                    open.iter_mut().for_each(|outer| outer.reference = None);
                } else if let Some(outer) = open.last_mut()
                    && let Some(place) = &outer.reference
                    && let Some(text) = line.line_at(0).and_then(|line| back_in_place(line.meaning(), place))
                {
                    outer.lines.push(text);
                }
                open.push(Open { reference, lines: Vec::new(), is_form: false });
            }
            ["0", "!LPE", "INLINE_END"] => close(&mut open, &mut files),
            _ => {
                if let Some(block) = open.last_mut() {
                    block.is_form |= Kind::of_header(line.text()).is_some_and(Kind::is_primitive);
                    let text = block.reference.as_ref().and_then(|place| back_in_place(line.meaning(), place));
                    block.lines.push(text.unwrap_or_else(|| line.text().to_owned()));
                }
            }
        }
    }
    while !open.is_empty() {
        close(&mut open, &mut files);
    }
    (files, wrong)
}

/// A line as it was before it was put where a reference says.
fn back_in_place(meaning: &Meaning, reference: &Reference) -> Option<String> {
    let back = reference.placement.inverse()?;
    let colour = |colour: Colour| if colour == reference.colour { Colour::MAIN } else { colour };
    match meaning {
        Meaning::Shape(shape) => {
            let mut shape = (**shape).clone().map(|point| back * point);
            shape.colour = colour(shape.colour);
            if back.matrix.determinant().is_negative() && shape.kind().is_face() {
                shape = shape.flipped();
            }
            Some(shape.to_string())
        }
        Meaning::Reference(inner) => {
            let placement = back * inner.placement;
            let inner = Reference { colour: colour(inner.colour), placement, name: inner.name.clone() };
            Some(inner.to_string())
        }
        Meaning::Textured(inner) => Some(format!("0 !: {}", back_in_place(inner, reference)?)),
        _ => None,
    }
}
