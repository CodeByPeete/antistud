use std::collections::BTreeSet;

use ldraw::{Change, Edit, Found, Inlining, LineId, Meaning, inline, restore};
use tools::{Select, counted};

use super::Action::{Do, Page};
use super::{Command, Group, Request, always, has_part, has_selection};
use crate::{Editor, Keys, Mark, Part, Places, Problem, Show, Span, Step, Tab, Viewing};

table! {
    Text;
    "find" "Find and replace" ["Find/Replace"] ["Ctrl+F"] has_part, does!(find);
    "header" "Header" ["LDraw Header"] [] in View always, does!(|_, viewing| show(viewing, Tab::Header));
    "problems" "Problems" ["Toggle Part Error List"] [] in View always,
        does!(|_, viewing| show(viewing, Tab::Problems));
    "fix-lines" "Fix these lines" ["Quick Fix"] ["Alt+F"] has_marked, does!(fix_lines);
    "fix-all" "Fix all problems" ["Quick Fix"] [] in Edit can_write, does!(fix_all);
    "toggle-comment" "Comment out, or back" ["Toggle Comment"] ["Ctrl+/"] has_marked,
        does!(|editor, viewing| toggle(editor, viewing, "0 //"));
    "toggle-texture" "Only with pictures, or always" ["Toggle TEXMAP"] [] has_marked,
        does!(|editor, viewing| toggle(editor, viewing, "0 !:"));
    "move-up" "Move lines up" ["Move Line Up"] ["Alt+ArrowUp"] has_marked,
        does!(|editor, viewing| move_lines(editor, viewing, true));
    "move-down" "Move lines down" ["Move Line Down"] ["Alt+ArrowDown"] has_marked,
        does!(|editor, viewing| move_lines(editor, viewing, false));
    "inline" "Put in the content of the file" ["Inline Selection"] ["Alt+I"] has_marked,
        does!(|editor, _| put_in(editor, Inlining::WithRemarks));
    "inline-plain" "Put in the content without remarks" ["Inline Selection (without comments)"] [] has_marked,
        does!(|editor, _| put_in(editor, Inlining::Plain));
    "inline-deep" "Put in the content down to the last file" ["Inline Selection Recursively"] [] has_marked,
        does!(|editor, _| put_in(editor, Inlining::Deep));
    "inline-linked" "Put in the content for now" ["Inline Selection (Linked)"] [] has_marked,
        does!(|editor, _| put_in(editor, Inlining::Linked));
    "restore" "Take the content out again" ["Revert Linked Inlining"] [] has_marked,
        does!(|editor, _| {
            change(editor, "Nothing here was put in for now", |_, part, lines| restore(part.document(), lines))
        });
    "round-lines" "Round these lines" ["Round Selection", "Round"] ["Alt+C"] has_marked,
        does!(|editor, viewing| super::now::now(editor, viewing, "round", &[]));
    "show-lines" "Show these lines again" ["Show"] ["Alt+S"] has_marked, does!(|editor, _| editor.show_selected());
    "insert-history" "Add a history line" ["Insert a history entry"] ["Ctrl+H"] can_write,
        does!(|editor, viewing| insert(editor, viewing, &editor.history_line()));
    "insert-keywords" "Add keywords" ["Insert a keywords entry"] ["Ctrl+Alt+K"] can_write,
        does!(|editor, viewing| insert(editor, viewing, "0 !KEYWORDS "));
    "insert-reference" "Add a subpart by name" ["Insert a subfile reference"] ["Ctrl+R"] can_write,
        does!(|editor, viewing| insert(editor, viewing, "1 16 0 0 0 1 0 0 0 1 0 0 0 1 "));
    "insert-mirrored" "Add a mirrored subpart by name" ["Insert a subfile reference mirrored on X"] ["Ctrl+Shift+R"]
        can_write, does!(|editor, viewing| insert(editor, viewing, "1 16 0 0 0 -1 0 0 0 1 0 0 0 1 "));
    "embed-picture" "Put a picture into the text" ["Import PNG-Image as !DATA"] [] in Edit can_write,
        Page(&Request::EmbedPicture);
    "save-embedded-pictures" "Save the pictures in these lines" ["Export !DATA as PNG-Image"] [] in File has_part,
        does!(|editor, _| Ok(Request::SavePictures(editor.embedded_pictures()?)));
    "insert-line" "Write a line" ["Add a comment or a header entry"] ["0"] in Edit can_write,
        does!(|editor, viewing| insert(editor, viewing, ""));
    "insert-at-cursor" "Add at the text cursor" ["Insert Objects Behind The Cursor Position (Text Editor)"] ["I"]
        in Edit always, does!(insert_at_cursor);
    "tie-point" "Change this point in all lines" ["Single Vertex Modification", "SyncEdit"] ["Alt+Shift+R"]
        can_write, does!(tie);
    "untie-point" "Change points in one line only" ["End SyncEdit"] ["Escape"] ties_point, does!(untie);
    "larger-text" "Larger text" ["Increase text size"] ["Ctrl++", "Ctrl+="] always,
        does!(|_, viewing| resize(viewing, viewing.places.text_size + 1));
    "smaller-text" "Smaller text" ["Decrease text size"] ["Ctrl+-"] always,
        does!(|_, viewing| resize(viewing, viewing.places.text_size.saturating_sub(1)));
    "show-in-text" "Show in the text" ["Show Selection in Text Editor"] [] in Select has_selection,
        does!(show_selected);
    "join-lines" "Put the lines together" ["Join Selection (Text Editor)"] [] in Edit
        |editor| can_write(editor) && has_selection(editor), does!(join);
    "reopen" "Open the closed part again" [] [] in File Editor::can_reopen, does!(|editor, _| editor.reopen());
}

fn ties_point(editor: &Editor) -> bool {
    editor.part().is_some_and(Part::ties_point)
}

fn can_write(editor: &Editor) -> bool {
    editor.part().is_some_and(|part| !part.is_read_only())
}

fn has_marked(editor: &Editor) -> bool {
    can_write(editor) && editor.part().is_some_and(|part| !part.marked.is_empty())
}

fn find(_: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    viewing.writing.search = Some(viewing.writing.search.map_or(0, |search| search.wrapping_add(1)));
    show(viewing, Tab::Text)
}

fn insert_at_cursor(editor: &mut Editor, _: &mut Viewing) -> Result<&'static str, Problem> {
    editor.inserts_at_cursor = !editor.inserts_at_cursor;
    let at_cursor = "New lines go below the text cursor";
    Ok(if editor.inserts_at_cursor { at_cursor } else { "New lines go to the end" })
}

fn untie(editor: &mut Editor, _: &mut Viewing) -> Result<String, Problem> {
    editor.untie_point();
    Ok("Points change in one line only".into())
}

fn tie(editor: &mut Editor, viewing: &mut Viewing) -> Result<String, Problem> {
    if ties_point(editor) {
        return untie(editor, viewing);
    }
    let count = editor.tie_point(None)?;
    Ok(format!("{} together now", counted(count, "line changes", "lines change")))
}

fn resize(viewing: &mut Viewing, size: u8) -> Result<(), Problem> {
    viewing.places.text_size = size.min(Places::LARGEST_TEXT);
    Ok(())
}

fn show_selected(editor: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    viewing.writing.show = Some(Show::line(editor.next_selected()?));
    show(viewing, Tab::Text)
}

/// Opens the place of the text with this in it.
pub(crate) fn show(viewing: &mut Viewing, tab: Tab) -> Result<(), Problem> {
    viewing.places.text = true;
    viewing.writing.tab = tab;
    Ok(())
}

fn insert(editor: &mut Editor, viewing: &mut Viewing, line: &str) -> Result<(), Problem> {
    viewing.writing.show = Some(Show { span: editor.insert_text(line)?, keys: Keys::Suggestions });
    show(viewing, Tab::Text)
}

fn fix_lines(editor: &mut Editor, _: &mut Viewing) -> Result<String, Problem> {
    Ok(match editor.fix_marked()? {
        0 => "Nothing here can be fixed".to_owned(),
        count => fixed(count),
    })
}

fn fixed(count: usize) -> String {
    counted(count, "problem fixed", "problems fixed")
}

fn fix_all(editor: &mut Editor, _: &mut Viewing) -> Result<String, Problem> {
    let count = editor.fix_all()?;
    Ok(match (count, editor.issues().len()) {
        (0, 0) => "No problems".to_owned(),
        (count, 0) => format!("{}, none left", fixed(count)),
        (count, left) => format!("{}, {left} left for you", fixed(count)),
    })
}

/// The positions of the lines that commands work on, without gaps between them.
fn block(part: &Part) -> Option<std::ops::RangeInclusive<usize>> {
    let positions = || part.marked.iter().filter_map(|line| part.document().position(*line));
    Some(positions().min()?..=positions().max()?)
}

/// Shows lines as the ones that are selected in the text.
fn show_block(viewing: &mut Viewing, part: &Part) {
    if let Some(block) = block(part) {
        let end = part.document().line_at(*block.end()).map_or(0, |line| line.text().len());
        let start = if block.start() == block.end() { end } else { 0 };
        let span =
            Span { start: Mark { line: *block.start(), column: start }, end: Mark { line: *block.end(), column: end } };
        viewing.writing.show = Some(Show { span, keys: Keys::Text });
    }
}

/// Takes these words from the beginning of lines, or puts them there.
fn toggle(editor: &mut Editor, viewing: &mut Viewing, words: &str) -> Result<(), Problem> {
    let part = editor.shown()?;
    let changed = |line: &LineId| {
        let line = part.document().line(*line)?;
        let text = line.text().strip_prefix(words).map(|text| text.strip_prefix(' ').unwrap_or(text));
        Some(Change::Replace(line.id(), text.map_or_else(|| format!("{words} {}", line.text()), str::to_owned)))
    };
    let edit: Edit = part.marked.iter().filter_map(changed).collect();
    editor.edit(&edit, Select::Same, Step::New)?;
    show_block(viewing, editor.shown()?);
    Ok(())
}

fn move_lines(editor: &mut Editor, viewing: &mut Viewing, up: bool) -> Result<(), Problem> {
    let part = editor.shown()?;
    let document = part.document();
    let Some(block) = block(part).map(|block| document.whole(block)) else { return Ok(()) };
    let beside = if up { block.start().checked_sub(1) } else { Some(block.end() + 1) };
    let Some(beside) = beside.filter(|at| *at < document.len()).map(|at| document.whole(at..=at)) else {
        return Ok(());
    };
    let count = block.clone().count();
    let (start, order, to): (_, Vec<usize>, _) = if up {
        (*beside.start(), block.chain(beside.clone()).collect(), *beside.start())
    } else {
        (*block.start(), beside.clone().chain(block.clone()).collect(), block.start() + beside.count())
    };
    editor.arrange(start, &order)?;
    let part = editor.part_mut()?;
    part.marked = part.document().lines().skip(to).take(count).map(|line| line.id()).collect();
    part.cursor = part.marked.last().map(|line| (*line, 0));
    show_block(viewing, part);
    Ok(())
}

/// Changes the lines that commands work on, or says why nothing does.
fn change(
    editor: &mut Editor,
    otherwise: &'static str,
    make: impl Fn(&Editor, &Part, &BTreeSet<LineId>) -> Edit,
) -> Result<Option<&'static str>, Problem> {
    let part = editor.shown()?;
    let edit = make(editor, part, &part.marked.iter().copied().collect());
    if edit.is_empty() {
        return Ok(Some(otherwise));
    }
    editor.edit(&edit, Select::Same, Step::New).map(|()| None)
}

fn put_in(editor: &mut Editor, how: Inlining) -> Result<Option<&'static str>, Problem> {
    let message = change(editor, "Put the text cursor on a line with a file first", |editor, part, lines| {
        inline(part.document(), part.file(), editor.library(), lines, how)
    })?;
    let part = editor.shown()?;
    let mut lines = part.marked().iter().filter_map(|line| part.document().line(*line));
    let named =
        lines.find_map(|line| if let Meaning::Reference(file) = line.meaning() { Some(&file.name) } else { None });
    match (message, named) {
        (Some(_), Some(name)) => Err(match editor.library().find(name) {
            Found::Missing => Problem::NoFile(name.clone()),
            Found::NotLoaded(_) => Problem::NotLoaded(name.clone()),
            Found::Here(..) => Problem::UsesItself(name.clone()),
        }),
        (message, _) => Ok(message),
    }
}

/// Puts all selected lines below the first one.
fn join(editor: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    let part = editor.shown()?;
    let document = part.document();
    let selected = part.selection().lines.iter().filter_map(|line| document.position(*line));
    let together: BTreeSet<usize> = selected.flat_map(|at| document.start_of(at)..=at).collect();
    let (Some(first), Some(last)) = (together.first().copied(), together.last().copied()) else {
        return Err(Problem::NothingSelected);
    };
    let others = (first..=last).filter(|at| !together.contains(at));
    let order: Vec<usize> = together.iter().copied().chain(others).collect();
    editor.arrange(first, &order)?;
    viewing.writing.show = Some(Show::line(first));
    show(viewing, Tab::Text)
}
