//! Commands, as the page and the command line give them.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use editor::{Command, Editor, Fit, Problem, Viewing, commands, fit};
use ldraw::Document;
use tools::Setup;

fn values(given: &[(&str, &str)]) -> Setup {
    given.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// proves: GEA-013
#[test]
fn a_point_is_selected_by_typed_coordinates() {
    let mut editor = Editor::new();
    editor.open("a.dat", None, Document::parse("2 24 0 0 0 1.5 -2 3\n"));
    let mut viewing = Viewing::default();
    let mut select = |given: &[(&str, &str)]| {
        let done = editor.run_with(&mut viewing, "select-point", &values(given));
        (done.map(|done| done.message), editor.part().unwrap().selection().points.len())
    };
    assert_eq!(select(&[("x", "3 / 2.0"), ("y", "-2"), ("z", "3")]), (Ok(None), 1));
    assert_eq!(select(&[("x", "7")]), (Ok(Some("There is no point".into())), 1), "the selection stays");
    assert_eq!(select(&[]), (Ok(None), 2), "untouched fields are 0, and the point is added");
    let mut wrong = |given: &[(&str, &str)]| matches!(select(given).0, Err(Problem::Tool(_)));
    assert!([("x", "two"), ("x", "1000001"), ("w", "1")].into_iter().map(|one| [one]).all(|one| wrong(&one)));
}

#[test]
fn every_command_has_a_name_of_its_own_and_a_usual_value_for_each_field() {
    let (editor, viewing) = (Editor::new(), Viewing::default());
    let mut names: Vec<_> = commands().map(|command| command.id).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), commands().count());
    for command in commands() {
        let usual = command.usual_setup(&editor, &viewing);
        assert!(command.fields().iter().all(|field| usual.contains_key(field.id)), "{}", command.id);
        assert_eq!(usual.len(), command.fields().len(), "{}", command.id);
    }
}

/// Who knows the original finds everything by the names it has there.
#[test]
fn commands_are_found_by_their_new_and_their_old_names() {
    let names = |command: &Command| [&[command.title][..], command.formerly].concat();
    let first = |typed: &str| {
        let found = commands().filter_map(|command| Some((fit(typed, &names(&command))?, command)));
        found.min_by_key(|(fit, _)| *fit).map(|(_, command)| command).unwrap()
    };
    assert_eq!((first("Top").id, first("bottom").id, first("Front").id), ("view-top", "view-bottom", "view-front"));
    for command in commands() {
        assert_eq!(first(command.title).title, command.title);
        for old in command.formerly {
            assert!(names(&first(old)).iter().any(|name| name.eq_ignore_ascii_case(old)), "{old}");
        }
    }
    let ranked = ["Sort", "Sort lines", "Now sort", "Resort", "Other"].map(|name| fit("sort", &[name]));
    let wanted = [Some((Fit::Same, 0)), Some((Fit::Beginning, 0)), Some((Fit::Words, 0)), Some((Fit::Inside, 0)), None];
    assert_eq!(ranked, wanted);
    assert_eq!(fit("above look", &["Look from above"]), Some((Fit::Words, 0)), "in any order");
}
