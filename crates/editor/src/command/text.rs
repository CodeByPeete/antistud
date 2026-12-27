use std::collections::BTreeSet;

use ldraw::{Change, Edit, Inlining, LineId, Meaning, Repair, inline, restore};
use tools::Select;

use super::{Action, Command, Done, Group};
use crate::{Editor, Keys, Mark, Part, Places, Problem, Show, Span, Step, Tab, Viewing};

/// A command for the text. Its keys count while somebody writes there.
const fn text(
    id: &'static str,
    title: &'static str,
    formerly: &'static [&'static str],
    keys: &'static [&'static str],
    ready: fn(&Editor) -> bool,
    action: fn(&mut Editor, &mut Viewing) -> Result<Done, Problem>,
) -> Command {
    Command { id, title, formerly, group: Group::Text, keys, ready, action: Action::Do(action) }
}

/// A command that can be used from everywhere.
const fn anywhere(group: Group, command: Command) -> Command {
    Command { group, ..command }
}

const fn always(_: &Editor) -> bool {
    true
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

pub(super) const COMMANDS: &[Command] = &[
    text(
        "find",
        "Find and replace",
        &["Find/Replace"],
        &["Ctrl+F"],
        |editor| editor.part().is_some(),
        |_, viewing| {
            show(viewing, Tab::Text);
            viewing.writing.search = Some(viewing.writing.search.map_or(0, |search| search.wrapping_add(1)));
            Ok(Done::default())
        },
    ),
    anywhere(
        Group::View,
        text("header", "Header", &["LDraw Header"], &[], always, |_, viewing| {
            show(viewing, Tab::Header);
            Ok(Done::default())
        }),
    ),
    anywhere(
        Group::View,
        text("problems", "Problems", &["Toggle Part Error List"], &[], always, |_, viewing| {
            show(viewing, Tab::Problems);
            Ok(Done::default())
        }),
    ),
    text("fix-lines", "Fix these lines", &["Quick Fix"], &["Alt+F"], has_lines, |editor, _| {
        Ok(match editor.fix_marked()? {
            0 => Done::said("Nothing here can be fixed"),
            count => Done::said(counted(count, "problem fixed", "problems fixed")),
        })
    }),
    anywhere(Group::Edit, text("fix-all", "Fix all problems", &["Quick Fix"], &[], can_write, fix_all)),
    text("toggle-comment", "Comment out, or back", &["Toggle Comment"], &["Ctrl+/"], has_lines, |editor, viewing| {
        toggle(editor, viewing, "0 //", "0 // ")
    }),
    text("toggle-texture", "Only with pictures, or always", &["Toggle TEXMAP"], &[], has_lines, |editor, viewing| {
        toggle(editor, viewing, "0 !:", "0 !: ")
    }),
    text("move-up", "Move lines up", &["Move Line Up"], &["Alt+ArrowUp"], has_lines, |editor, viewing| {
        move_lines(editor, viewing, true)
    }),
    text("move-down", "Move lines down", &["Move Line Down"], &["Alt+ArrowDown"], has_lines, |editor, viewing| {
        move_lines(editor, viewing, false)
    }),
    text("inline", "Put in the content of the file", &["Inline Selection"], &["Alt+I"], has_lines, |editor, _| {
        put_in(editor, Inlining::WithRemarks)
    }),
    text(
        "inline-plain",
        "Put in the content without remarks",
        &["Inline Selection (without comments)"],
        &[],
        has_lines,
        |editor, _| put_in(editor, Inlining::Plain),
    ),
    text(
        "inline-deep",
        "Put in the content down to the last file",
        &["Inline Selection Recursively"],
        &[],
        has_lines,
        |editor, _| put_in(editor, Inlining::Deep),
    ),
    text("inline-linked", "Put in the content for now", &["Inline Selection (Linked)"], &[], has_lines, |editor, _| {
        put_in(editor, Inlining::Linked)
    }),
    text("restore", "Take the content out again", &["Revert Linked Inlining"], &[], has_lines, |editor, _| {
        let part = editor.part().ok_or(Problem::NoPart)?;
        let edit = restore(part.document(), &marked(part));
        if edit.is_empty() {
            return Ok(Done::said("Nothing here was put in for now"));
        }
        editor.edit(&edit, Select::Same, Step::New).map(|()| Done::default())
    }),
    text(
        "insert-history",
        "Add a history line",
        &["Insert a history entry"],
        &["Ctrl+H"],
        can_write,
        |editor, viewing| {
            let line = editor.history_line();
            insert(editor, viewing, &line)
        },
    ),
    text("insert-keywords", "Add keywords", &["Insert a keywords entry"], &["Ctrl+K"], can_write, |editor, viewing| {
        insert(editor, viewing, "0 !KEYWORDS ")
    }),
    text(
        "insert-reference",
        "Add a subpart by name",
        &["Insert a subfile reference"],
        &["Ctrl+R"],
        can_write,
        |editor, viewing| insert(editor, viewing, "1 16 0 0 0 1 0 0 0 1 0 0 0 1 "),
    ),
    text(
        "insert-mirrored",
        "Add a mirrored subpart by name",
        &["Insert a subfile reference mirrored on X"],
        &["Ctrl+Shift+R"],
        can_write,
        |editor, viewing| insert(editor, viewing, "1 16 0 0 0 -1 0 0 0 1 0 0 0 1 "),
    ),
    anywhere(
        Group::Edit,
        text(
            "insert-line",
            "Write a line",
            &["Add a comment or a header entry"],
            &["0"],
            can_write,
            |editor, viewing| insert(editor, viewing, ""),
        ),
    ),
    anywhere(
        Group::Edit,
        text(
            "insert-at-cursor",
            "Add at the text cursor",
            &["Insert Objects Behind The Cursor Position (Text Editor)"],
            &["I"],
            always,
            |editor, _| {
                editor.inserts_at_cursor = !editor.inserts_at_cursor;
                let at_cursor = "New lines go below the text cursor";
                Ok(Done::said(if editor.inserts_at_cursor { at_cursor } else { "New lines go to the end" }))
            },
        ),
    ),
    text(
        "tie-point",
        "Change this point in all lines",
        &["Single Vertex Modification", "SyncEdit"],
        &["Alt+Shift+R"],
        can_write,
        |editor, _| {
            if editor.part().is_some_and(Part::ties_point) {
                editor.untie_point();
                return Ok(Done::said("Points change in one line only"));
            }
            let count = editor.tie_point(None)?;
            Ok(Done::said(format!("{} together now", counted(count, "line changes", "lines change"))))
        },
    ),
    text(
        "untie-point",
        "Change points in one line only",
        &["End SyncEdit"],
        &["Escape"],
        |editor| editor.part().is_some_and(Part::ties_point),
        |editor, _| {
            editor.untie_point();
            Ok(Done::said("Points change in one line only"))
        },
    ),
    text("larger-text", "Larger text", &["Increase text size"], &["Ctrl++", "Ctrl+="], always, |_, viewing| {
        viewing.places.text_size = (viewing.places.text_size + 1).min(Places::LARGEST_TEXT);
        Ok(Done::default())
    }),
    text("smaller-text", "Smaller text", &["Decrease text size"], &["Ctrl+-"], always, |_, viewing| {
        viewing.places.text_size = viewing.places.text_size.saturating_sub(1);
        Ok(Done::default())
    }),
    anywhere(
        Group::Select,
        text(
            "show-in-text",
            "Show in the text",
            &["Show Selection in Text Editor"],
            &[],
            has_selection,
            |editor, viewing| {
                let line = editor.next_selected()?;
                show(viewing, Tab::Text);
                viewing.writing.show = Some(Show::line(line));
                Ok(Done::default())
            },
        ),
    ),
    anywhere(
        Group::Edit,
        text(
            "join-lines",
            "Put the lines together",
            &["Join Selection (Text Editor)"],
            &[],
            |editor| can_write(editor) && has_selection(editor),
            join,
        ),
    ),
    anywhere(
        Group::File,
        text(
            "close",
            "Close the part",
            &["Close tab"],
            &[],
            |editor| editor.part().is_some(),
            |editor, _| {
                let part = editor.part().ok_or(Problem::NoPart)?;
                let (id, name, is_changed) = (part.id(), part.name().to_owned(), part.is_changed());
                editor.close(id);
                let kept =
                    format!("{name} has changes that aren't saved. \"Open the closed part again\" brings it back");
                Ok(if is_changed { Done::said(kept) } else { Done::default() })
            },
        ),
    ),
    anywhere(
        Group::File,
        text(
            "reopen",
            "Open the closed part again",
            &[],
            &[],
            |editor| editor.can_reopen(),
            |editor, _| {
                editor.reopen();
                Ok(Done::default())
            },
        ),
    ),
];

fn show(viewing: &mut Viewing, tab: Tab) {
    viewing.places.text = true;
    viewing.writing.tab = tab;
}

fn counted(count: usize, one: &str, several: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { several })
}

fn marked(part: &Part) -> BTreeSet<LineId> {
    part.marked.iter().copied().collect()
}

fn insert(editor: &mut Editor, viewing: &mut Viewing, line: &str) -> Result<Done, Problem> {
    let span = editor.insert_line(line)?;
    show(viewing, Tab::Text);
    viewing.writing.show = Some(Show { span, keys: Keys::Suggestions });
    Ok(Done::default())
}

fn fix_all(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    let mut found = editor.issues().to_vec();
    found.retain(|issue| matches!(issue.kind.repair(), Repair::Safe(_)));
    editor.fix(&found)?;
    let left = editor.issues().len();
    Ok(Done::said(match (found.len(), left) {
        (0, 0) => "No problems".to_owned(),
        (fixed, 0) => format!("{}, none left", counted(fixed, "problem fixed", "problems fixed")),
        (fixed, left) => format!("{}, {left} left for you", counted(fixed, "problem fixed", "problems fixed")),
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

fn toggle(editor: &mut Editor, viewing: &mut Viewing, start: &str, full: &str) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let changed = |line: &LineId| {
        let line = part.document().line(*line)?;
        let text = line.text().strip_prefix(full).or_else(|| line.text().strip_prefix(start));
        Some(Change::Replace(line.id(), text.map_or_else(|| format!("{full}{}", line.text()), str::to_owned)))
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

fn put_in(editor: &mut Editor, how: Inlining) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let edit = inline(part.document(), part.file(), editor.library(), &marked(part), how);
    if edit.is_empty() {
        return Ok(Done::said("Put the text cursor on a line with a file first"));
    }
    editor.edit(&edit, Select::Same, Step::New).map(|()| Done::default())
}

/// Puts all selected lines below the first one.
fn join(editor: &mut Editor, viewing: &mut Viewing) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let document = part.document();
    let selected = part.selection().lines.iter().filter_map(|line| document.position(*line));
    // A line that turns the next one inside out goes with it.
    let with_inversion = |at: usize| {
        let before =
            (0..at).rev().find(|at| document.line_at(*at).is_some_and(|line| *line.meaning() != Meaning::Blank));
        let turns = |at: &usize| document.line_at(*at).is_some_and(|line| *line.meaning() == Meaning::InvertNext);
        before.filter(turns).into_iter().chain([at])
    };
    let together: BTreeSet<usize> = selected.flat_map(with_inversion).collect();
    let (Some(first), Some(last)) = (together.first().copied(), together.last().copied()) else {
        return Err(Problem::NothingSelected);
    };
    let others = (first..=last).filter(|at| !together.contains(at));
    let order: Vec<usize> = together.iter().copied().chain(others).collect();
    editor.arrange(first, &order)?;
    show(viewing, Tab::Text);
    viewing.writing.show = Some(Show::line(first));
    Ok(Done::default())
}
