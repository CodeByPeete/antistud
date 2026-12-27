//! What the original can't be asked for, because it depends on its windows or on chance, and what only we do.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::change;
use tools::Refusal;

/// proves: INT-209
#[test]
fn snaps_to_the_grid() {
    let part = "2 24 .74 -.75 1.3 .76 2.25 -1.4";
    let (text, _) = change("snap-to-grid", part, &[("size", ".5"), ("axes", "XY")]).unwrap();
    // A point in the middle goes towards 0.
    assert_eq!(text, "2 24 .5 -.5 1.3 1 2 -1.4");
}

/// proves: INT-147 DLG-098
#[test]
fn puts_points_onto_a_line() {
    let line = ("onto", "0 0 0 10 20 5");
    let (text, _) = change("set-coordinates", "2 24 5 1 1 2 3 3", &[line, ("axes", "YZ")]).unwrap();
    assert_eq!(text, "2 24 5 10 2.5 2 4 1", "the coordinate that stays says where on the line");
    let (text, _) = change("set-coordinates", "2 24 5 1 1 2 3 3", &[line, ("axes", "Z")]).unwrap();
    assert_eq!(text, "2 24 5 1 2.5 2 3 1");
    let turned = ("frame", "1 0 0 0 1 0 -1 0 0 0 0 1");
    let (text, _) = change("set-coordinates", "2 24 5 1 1 2 3 3", &[line, turned, ("axes", "XZ")]).unwrap();
    assert_eq!(text, "2 24 5 10 2.5 2 4 1", "X of the handle is what the part calls Y");
    let flat = ("onto", "0 0 0 0 1 0");
    let refusal = change("set-coordinates", "2 24 5 1 1 2 3 3", &[flat, ("axes", "Y")]).unwrap_err();
    assert!(matches!(refusal, Refusal::Impossible(_)));
}

/// proves: GEB-046
#[test]
fn colours_are_random_but_repeat() {
    let part = "3 16 0 0 0 1 0 0 0 1 0\n3 16 0 0 0 1 0 0 0 0 1\n2 24 0 0 0 1 0 0";
    let coloured = |variation| change("random-colours", part, &[("variation", variation)]).unwrap().0;
    let first = coloured("1");
    let mut colours: Vec<&str> = first.lines().filter_map(|line| line.split(' ').nth(1)).collect();
    assert!(colours.iter().all(|colour| colour.starts_with("0x2")));
    colours.sort_unstable();
    colours.dedup();
    assert_eq!(colours.len(), 3);
    assert_eq!(first, coloured("1"));
    assert_ne!(first, coloured("2"));
}

/// proves: DLG-111a
#[test]
fn slanting_needs_two_axes() {
    let given = [("x", "0 0 0 2 0 0"), ("y", "0 0 0 0 4 0")];
    let (_, output) = change("slanted-matrix", "", &given).unwrap();
    assert_eq!(output.text.as_deref(), Some("1 16 1 2 0 1 0 0 0 2 0 0 0 1 "));
    // Empty fields are how axes are forgotten.
    let without = [given[0], ("y", "")];
    assert!(matches!(change("slanted-matrix", "", &without), Err(Refusal::NeedsSelection(_))));
}
