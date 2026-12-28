use std::collections::BTreeSet;

use ldraw::{Change, Edit, Inlining, LineId, Repair, inline, restore};
use tools::Select;

use super::{Action, Command, Done, Group};
use crate::{Editor, Keys, Mark, Part, Places, Problem, Show, Span, Step, Tab, Viewing};

const fn always(_: &Editor) -> bool {
    true
}

fn is_open(editor: &Editor) -> bool {
    editor.part().is_some()
}

fn ties_point(editor: &Editor) -> bool {
    editor.part().is_some_and(Part::ties_point)
}

fn can_write(editor: &Editor) -> bool {
    editor.part().is_some_and(|part| !part.is_read_only())
}

fn has_lines(editor: &Editor) -> bool {
    can_write(editor) && editor.part().is_some_and(|part| !part.marked.is_empty())
}

fn has_selection(editor: &Editor) -> bool {
    editor.part().is_some_and(|part| !part.selection().is_empty())
}

/// One row for each command: its name, its title, what it was called, its keys, its group, when it can be used, and
/// what it does.
macro_rules! commands {
    ($($id:literal $title:literal $formerly:tt $keys:tt $group:ident $ready:expr, $action:expr;)*) => {
        pub(super) const COMMANDS: &[Command] = &[$(Command {
            id: $id,
            title: $title,
            formerly: &$formerly,
            group: Group::$group,
            keys: &$keys,
            ready: $ready,
            action: Action::Do($action),
            on: None,
        },)*];
    };
}

commands! {
    "find" "Find and replace" ["Find/Replace"] ["Ctrl+F"] Text is_open, find;
    "header" "Header" ["LDraw Header"] [] View always, |_, viewing| show(viewing, Tab::Header);
    "problems" "Problems" ["Toggle Part Error List"] [] View always, |_, viewing| show(viewing, Tab::Problems);
    "fix-lines" "Fix these lines" ["Quick Fix"] ["Alt+F"] Text has_lines, fix_lines;
    "fix-all" "Fix all problems" ["Quick Fix"] [] Edit can_write, fix_all;
    "toggle-comment" "Comment out, or back" ["Toggle Comment"] ["Ctrl+/"] Text has_lines,
        |editor, viewing| toggle(editor, viewing, "0 //");
    "toggle-texture" "Only with pictures, or always" ["Toggle TEXMAP"] [] Text has_lines,
        |editor, viewing| toggle(editor, viewing, "0 !:");
    "move-up" "Move lines up" ["Move Line Up"] ["Alt+ArrowUp"] Text has_lines,
        |editor, viewing| move_lines(editor, viewing, true);
    "move-down" "Move lines down" ["Move Line Down"] ["Alt+ArrowDown"] Text has_lines,
        |editor, viewing| move_lines(editor, viewing, false);
    "inline" "Put in the content of the file" ["Inline Selection"] ["Alt+I"] Text has_lines,
        |editor, _| put_in(editor, Inlining::WithRemarks);
    "inline-plain" "Put in the content without remarks" ["Inline Selection (without comments)"] [] Text has_lines,
        |editor, _| put_in(editor, Inlining::Plain);
    "inline-deep" "Put in the content down to the last file" ["Inline Selection Recursively"] [] Text has_lines,
        |editor, _| put_in(editor, Inlining::Deep);
    "inline-linked" "Put in the content for now" ["Inline Selection (Linked)"] [] Text has_lines,
        |editor, _| put_in(editor, Inlining::Linked);
    "restore" "Take the content out again" ["Revert Linked Inlining"] [] Text has_lines,
        |editor, _| change(editor, "Nothing here was put in for now", |_, part, lines| restore(part.document(), lines));
    "insert-history" "Add a history line" ["Insert a history entry"] ["Ctrl+H"] Text can_write,
        |editor, viewing| insert(editor, viewing, &editor.history_line());
    "insert-keywords" "Add keywords" ["Insert a keywords entry"] ["Ctrl+K"] Text can_write,
        |editor, viewing| insert(editor, viewing, "0 !KEYWORDS ");
    "insert-reference" "Add a subpart by name" ["Insert a subfile reference"] ["Ctrl+R"] Text can_write,
        |editor, viewing| insert(editor, viewing, "1 16 0 0 0 1 0 0 0 1 0 0 0 1 ");
    "insert-mirrored" "Add a mirrored subpart by name" ["Insert a subfile reference mirrored on X"] ["Ctrl+Shift+R"]
        Text can_write, |editor, viewing| insert(editor, viewing, "1 16 0 0 0 -1 0 0 0 1 0 0 0 1 ");
    "insert-line" "Write a line" ["Add a comment or a header entry"] ["0"] Edit can_write,
        |editor, viewing| insert(editor, viewing, "");
    "insert-at-cursor" "Add at the text cursor" ["Insert Objects Behind The Cursor Position (Text Editor)"] ["I"]
        Edit always, insert_at_cursor;
    "tie-point" "Change this point in all lines" ["Single Vertex Modification", "SyncEdit"] ["Alt+Shift+R"]
        Text can_write, tie;
    "untie-point" "Change points in one line only" ["End SyncEdit"] ["Escape"] Text ties_point, untie;
    "larger-text" "Larger text" ["Increase text size"] ["Ctrl++", "Ctrl+="] Text always,
        |_, viewing| resize(viewing, viewing.places.text_size + 1);
    "smaller-text" "Smaller text" ["Decrease text size"] ["Ctrl+-"] Text always,
        |_, viewing| resize(viewing, viewing.places.text_size.saturating_sub(1));
    "show-in-text" "Show in the text" ["Show Selection in Text Editor"] [] Select has_selection, show_selected;
    "join-lines" "Put the lines together" ["Join Selection (Text Editor)"] [] Edit
        |editor| can_write(editor) && has_selection(editor), join;
    "close" "Close the part" ["Close tab"] [] File is_open, close;
    "reopen" "Open the closed part again" [] [] File Editor::can_reopen, reopen;
}

fn find(_: &mut Editor, viewing: &mut Viewing) -> Result<Done, Problem> {
    viewing.writing.search = Some(viewing.writing.search.map_or(0, |search| search.wrapping_add(1)));
    show(viewing, Tab::Text)
}

fn insert_at_cursor(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    editor.inserts_at_cursor = !editor.inserts_at_cursor;
    let at_cursor = "New lines go below the text cursor";
    Ok(Done::said(if editor.inserts_at_cursor { at_cursor } else { "New lines go to the end" }))
}

fn untie(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    editor.untie_point();
    Ok(Done::said("Points change in one line only"))
}

fn tie(editor: &mut Editor, viewing: &mut Viewing) -> Result<Done, Problem> {
    if ties_point(editor) {
        return untie(editor, viewing);
    }
    let count = editor.tie_point(None)?;
    Ok(Done::said(format!("{} together now", counted(count, "line changes", "lines change"))))
}

fn resize(viewing: &mut Viewing, size: u8) -> Result<Done, Problem> {
    viewing.places.text_size = size.min(Places::LARGEST_TEXT);
    Ok(Done::default())
}

fn show_selected(editor: &mut Editor, viewing: &mut Viewing) -> Result<Done, Problem> {
    viewing.writing.show = Some(Show::line(editor.next_selected()?));
    show(viewing, Tab::Text)
}

fn close(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let kept = part.is_changed().then(|| {
        format!("{} has changes that aren't saved. \"Open the closed part again\" brings it back", part.name())
    });
    let id = part.id();
    editor.close(id);
    Ok(Done { message: kept, request: None })
}

fn reopen(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    editor.reopen();
    Ok(Done::default())
}

fn show(viewing: &mut Viewing, tab: Tab) -> Result<Done, Problem> {
    viewing.places.text = true;
    viewing.writing.tab = tab;
    Ok(Done::default())
}

/// A number with its word.
pub fn counted(count: usize, one: &str, several: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { several })
}

fn insert(editor: &mut Editor, viewing: &mut Viewing, line: &str) -> Result<Done, Problem> {
    viewing.writing.show = Some(Show { span: editor.insert_line(line)?, keys: Keys::Suggestions });
    show(viewing, Tab::Text)
}

fn fix_lines(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    Ok(match editor.fix_marked()? {
        0 => Done::said("Nothing here can be fixed"),
        count => Done::said(fixed(count)),
    })
}

fn fixed(count: usize) -> String {
    counted(count, "problem fixed", "problems fixed")
}

fn fix_all(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    let mut found = editor.issues().to_vec();
    found.retain(|issue| matches!(issue.kind.repair(), Repair::Safe(_)));
    let count = editor.fix(&found)?;
    Ok(Done::said(match (count, editor.issues().len()) {
        (0, 0) => "No problems".to_owned(),
        (count, 0) => format!("{}, none left", fixed(count)),
        (count, left) => format!("{}, {left} left for you", fixed(count)),
    }))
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
fn toggle(editor: &mut Editor, viewing: &mut Viewing, words: &str) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let changed = |line: &LineId| {
        let line = part.document().line(*line)?;
        let text = line.text().strip_prefix(words).map(|text| text.strip_prefix(' ').unwrap_or(text));
        Some(Change::Replace(line.id(), text.map_or_else(|| format!("{words} {}", line.text()), str::to_owned)))
    };
    let edit: Edit = part.marked.iter().filter_map(changed).collect();
    editor.edit(&edit, Select::Same, Step::New)?;
    show_block(viewing, editor.part().ok_or(Problem::NoPart)?);
    Ok(Done::default())
}

fn move_lines(editor: &mut Editor, viewing: &mut Viewing, up: bool) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let Some(block) = block(part) else { return Ok(Done::default()) };
    let (first, last) = (*block.start(), *block.end());
    if first == 0 && up || last + 1 >= part.document().len() && !up {
        return Ok(Done::default());
    }
    let (start, order): (usize, Vec<usize>) = if up {
        (first - 1, block.chain([first - 1]).collect())
    } else {
        (first, std::iter::once(last + 1).chain(block).collect())
    };
    editor.arrange(start, &order)?;
    let part = editor.part_mut()?;
    let start = if up { start } else { start + 1 };
    part.marked = part.document().lines().skip(start).take(last + 1 - first).map(|line| line.id()).collect();
    part.cursor = part.marked.last().map(|line| (*line, 0));
    show_block(viewing, part);
    Ok(Done::default())
}

/// Changes the lines that commands work on, or says why nothing does.
fn change(
    editor: &mut Editor,
    otherwise: &str,
    make: impl Fn(&Editor, &Part, &BTreeSet<LineId>) -> Edit,
) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let edit = make(editor, part, &part.marked.iter().copied().collect());
    if edit.is_empty() {
        return Ok(Done::said(otherwise));
    }
    editor.edit(&edit, Select::Same, Step::New).map(|()| Done::default())
}

fn put_in(editor: &mut Editor, how: Inlining) -> Result<Done, Problem> {
    change(editor, "Put the text cursor on a line with a file first", |editor, part, lines| {
        inline(part.document(), part.file(), editor.library(), lines, how)
    })
}

/// Puts all selected lines below the first one.
fn join(editor: &mut Editor, viewing: &mut Viewing) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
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
