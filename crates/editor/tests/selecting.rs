//! Selecting by hand and by command, and hiding, in small parts.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, Table, at};
use editor::{Held, Problem};
use ldraw::{Colour, Palette};
use tools::{Kinds, Setup};

/// Seen from the front: a square with an edge and a conditional line on its left side, a triangle to the right of it,
/// an angle in front of nothing, and a file with a line and a triangle below.
const PART: &str = "\
4 1 -10 -10 0 -10 10 0 10 10 0 10 -10 0
2 24 -10 -10 0 -10 10 0
5 24 -10 -10 0 -10 10 0 20 0 0 10 0 5
3 2 20 -10 0 20 10 0 40 10 0
0 !LPE PROTRACTOR 4 60 0 0 80 0 0 60 20 0
0 !LPE DISTANCE 4 60 -10 0 80 -10 0
1 4 0 40 0 1 0 0 0 1 0 0 0 1 two.dat";
const TWO: &str = "2 24 -10 0 0 10 0 0\n3 16 -10 5 0 0 15 0 10 5 0";

fn table() -> Table {
    let mut bench = Bench::new(PART).with_file("two.dat", TWO);
    bench.viewing.eye_mut().look_from(editor::Viewpoint::Front);
    bench.viewing.eye_mut().camera.scale = 10.0;
    Table::new(bench)
}

const CONTROL: Held = Held { control: true, shift: false, alt: false };
const CONTROL_ALT: Held = Held { control: true, shift: false, alt: true };

impl Table {
    /// The selected lines, the single shapes of files and the number of points, after a rectangle.
    fn picked(&mut self, aim: &str, from: [f64; 2], to: [f64; 2]) -> (Vec<usize>, Vec<u32>, usize) {
        self.bench.run(aim);
        self.drag(from, to);
        self.now()
    }

    fn now(&self) -> (Vec<usize>, Vec<u32>, usize) {
        let selection = self.bench.editor.part().unwrap().selection();
        (self.bench.selected(), selection.inside.iter().map(|(_, place)| *place).collect(), selection.points.len())
    }
}

/// proves: INT-105 INT-106 INT-107 INT-108
#[test]
fn the_pointer_takes_what_it_looks_for() {
    let mut table = table();
    let (from, to) = ([-30.0, -30.0], [90.0, 70.0]);
    assert_eq!(table.picked("aim-points", from, to), (vec![], vec![], 4 + 3 + 3 + 2 + 5));
    assert_eq!(table.picked("aim-faces", from, to), (vec![0, 3, 4], vec![1], 0));
    assert_eq!(table.picked("aim-edges", from, to), (vec![1, 2, 5], vec![0], 0));
    assert_eq!(table.picked("aim-subparts", from, to), (vec![6], vec![], 0));
    assert_eq!(table.picked("aim-faces", [70.0, 0.0], [70.0, 0.0]), (vec![4], vec![], 0));
    assert_eq!(table.picked("aim-faces", [55.0, -5.0], [85.0, 5.0]).0, [], "only one leg of the angle is inside");
}

/// proves: INT-005a
#[test]
fn a_rectangle_with_one_point_takes_what_meets_there_and_an_empty_one_nothing() {
    let mut table = table();
    assert_eq!(table.picked("aim-faces", [18.0, -12.0], [24.0, -8.0]), (vec![3], vec![], 0));
    assert_eq!(table.picked("aim-edges", [-12.0, -12.0], [-8.0, -8.0]), (vec![1, 2], vec![], 0));
    assert_eq!(table.picked("aim-faces", [-3.0, -3.0], [3.0, 3.0]), (vec![], vec![], 0), "it is in a surface");
}

/// proves: INT-007
#[test]
fn control_and_alt_let_go_of_what_is_selected_in_a_rectangle() {
    let mut table = table();
    let (from, to) = ([-12.0, -12.0], [12.0, 12.0]);
    assert_eq!(table.picked("aim-edges", [-10.0, 0.0], [-10.0, 0.0]).0, [1, 2]);
    table.bench.select(&[1, 5]);
    table.held = CONTROL;
    assert_eq!(table.picked("aim-edges", from, to).0, [1, 2, 5]);
    table.bench.select(&[1, 5]);
    table.held = CONTROL_ALT;
    assert_eq!(table.picked("aim-edges", from, to).0, [2, 5]);
}

#[test]
fn a_single_shape_can_be_taken_out_of_a_file() {
    let mut table = table();
    table.bench.select(&[6]);
    table.held = CONTROL;
    assert_eq!(table.picked("aim-faces", [0.0, 50.0], [0.0, 50.0]), (vec![], vec![0], 0));
    assert_eq!(table.picked("aim-faces", [0.0, 50.0], [0.0, 50.0]), (vec![], vec![0, 1], 0));
}

/// proves: INT-012
#[test]
fn a_press_lets_go_of_a_background_picture() {
    let picture = "0 !LPE PNG 0 0 0 0 0 0 1 1 a.png";
    let mut table = Table::new(Bench::new(&format!("{picture}\n3 1 20 -10 0 20 10 0 40 10 0")));
    table.bench.select(&[0]);
    table.held = CONTROL;
    table.click([-30.0, 0.0]);
    assert!(table.bench.selected().is_empty());
}

/// proves: GEA-007
#[test]
fn the_pointer_can_go_through_transparent_surfaces() {
    let mut table = table();
    let glass = "4 36 -10 -10 -5 -10 10 -5 10 10 -5 10 -10 -5";
    let behind_file = "3 1 -10 45 5 0 55 5 10 45 5";
    let mut bench = Bench::new(&format!("{glass}\n{PART}\n{behind_file}")).with_file("two.dat", TWO);
    let colour = "0 !COLOUR Glass CODE 36 VALUE #C91A09 EDGE #880000 ALPHA 128";
    bench.editor.set_palette(Palette::read(colour));
    table.bench.editor = bench.editor;
    let mut taken = |at| table.picked("aim-faces", at, at);
    assert_eq!([[2.0, 0.0], [0.0, 50.0]].map(&mut taken), [(vec![0], vec![], 0), (vec![], vec![1], 0)]);
    table.bench.run("select-through");
    let mut taken = |at| table.picked("aim-faces", at, at);
    assert_eq!([[2.0, 0.0], [0.0, 50.0]].map(&mut taken), [(vec![1], vec![], 0), (vec![8], vec![], 0)]);
}

/// proves: GEA-038
#[test]
fn only_some_kinds_can_be_selected() {
    let mut table = table();
    let (from, to) = ([-30.0, -30.0], [90.0, 70.0]);
    let picked = |table: &mut Table, aim| table.picked(aim, from, to);
    table.bench.run("select-kind-quads");
    assert_eq!(picked(&mut table, "aim-faces"), (vec![3, 4], vec![1], 0));
    table.bench.run("select-kind-triangles");
    assert_eq!(picked(&mut table, "aim-faces"), (vec![3, 4], vec![1], 0), "nothing can be taken, so nothing changes");
    table.bench.run("select-kind-lines");
    assert_eq!(picked(&mut table, "aim-edges").0, [2]);
    table.bench.run("select-kind-points");
    table.bench.run("select-all");
    assert_eq!(table.now(), (vec![2], vec![], 0));
    table.bench.run("select-kind-conditionals");
    assert_eq!(table.bench.viewing.kinds, Kinds::NONE);
    table.bench.run("select-any-kind");
    assert_eq!(table.bench.viewing.kinds, Kinds::ALL);
    table.bench.run("select-no-kind");
    table.bench.run("cancel");
    assert_eq!(table.bench.viewing.kinds, Kinds::ALL);
}

/// proves: INT-109
#[test]
fn one_kind_can_be_let_go() {
    let mut table = table();
    let all: Vec<_> = (0..7).collect();
    let mut left = |aim: &str, keeps: &str| {
        let bench = &mut table.bench;
        bench.select(&all);
        bench.run(aim);
        let values = Setup::from([("keeps_subparts".to_owned(), keeps.to_owned())]);
        bench.editor.run_with(&mut bench.viewing, "deselect-kind", &values).unwrap();
        table.now()
    };
    assert_eq!(left("aim-faces", "false"), (vec![1, 2, 5], vec![0], 0));
    assert_eq!(left("aim-faces", "true"), (vec![1, 2, 5, 6], vec![], 0));
    assert_eq!(left("aim-edges", "false"), (vec![0, 3, 4], vec![1], 0));
    assert_eq!(left("aim-subparts", "false"), (vec![0, 1, 2, 3, 4, 5], vec![], 0));
    assert_eq!(left("aim-subparts", "true"), (all.clone(), vec![], 0));
}

/// proves: GEA-072
#[test]
fn next_and_previous_follow_the_text() {
    let mut bench = Bench::new("0 a\n2 24 0 0 0 1 0 0\n0 b\n2 24 0 0 0 2 0 0\n2 24 0 0 0 3 0 0");
    let mut go = |id: &str| {
        bench.run(id);
        bench.selected()
    };
    assert_eq!(["select-next", "select-next", "select-next", "select-next"].map(&mut go), [[1], [3], [4], [1]]);
    assert_eq!(["select-previous", "select-previous"].map(&mut go), [[4], [3]]);
    bench.run("hide");
    bench.select(&[1]);
    bench.run("select-next");
    assert_eq!(bench.selected(), [4], "what is hidden is left out");
}

/// proves: GEA-041
#[test]
fn new_shapes_take_the_colour_of_the_first_selected_one() {
    let mut table = table();
    let mut colour = |lines: &[usize]| {
        table.bench.select(lines);
        table.bench.run("take-colour");
        table.bench.viewing.rules.colour
    };
    assert_eq!(colour(&[6, 3]), Colour::parse("2").unwrap());
    assert_eq!(colour(&[6]), Colour::parse("4").unwrap());
    assert_eq!(colour(&[]), Colour::parse("4").unwrap(), "it stays");
}

/// proves: GEA-083 GEA-084 GEA-085
#[test]
fn only_some_lines_are_shown_until_undo() {
    let mut table = table();
    let hidden = |table: &Table| {
        let part = table.bench.editor.part().unwrap();
        let mut lines: Vec<_> =
            part.hidden().lines.iter().map(|line| part.document().position(*line).unwrap()).collect();
        lines.sort_unstable();
        lines
    };
    let text = table.bench.text();
    table.bench.select(&[3, 6]);
    table.bench.run("show-only");
    assert_eq!((hidden(&table), table.bench.selected()), (vec![0, 1, 2, 4, 5], vec![3, 6]));
    assert_eq!(table.picked("aim-faces", [-30.0, -30.0], [90.0, 70.0]), (vec![3], vec![1], 0));
    table.bench.run("show-all");
    assert!(hidden(&table).is_empty());
    table.bench.select(&[4, 3]);
    table.bench.run("show-until");
    assert_eq!((hidden(&table), table.bench.selected()), (vec![4, 5, 6], vec![0, 1, 2, 3]));
    table.bench.select(&[0]);
    table.bench.run("hide");
    assert_eq!((hidden(&table), table.bench.selected()), (vec![0, 4, 5, 6], vec![]));
    table.bench.run("undo");
    assert_eq!((hidden(&table), table.bench.selected()), (vec![4, 5, 6], vec![0]));
    table.bench.run("undo");
    assert_eq!(hidden(&table), []);
    table.bench.run("redo");
    assert_eq!(hidden(&table), [4, 5, 6]);
    assert_eq!(table.bench.text(), text, "it is never in the file");
    assert!(!table.bench.editor.part().unwrap().is_changed());
}

#[test]
fn hiding_needs_more_than_points() {
    let mut bench = Bench::new("2 24 0 0 0 1 0 0");
    bench.select_points(&[at(0, 0, 0)]);
    assert!(matches!(bench.editor.hide(), Err(Problem::NothingSelected)));
}

#[test]
fn what_belongs_to_the_selection_is_one_command_away() {
    let mut table = table();
    let mut after = |id: &str, values: &[(&str, &str)]| {
        let bench = &mut table.bench;
        bench.select(&[1]);
        let values = values.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        bench.editor.run_with(&mut bench.viewing, id, &values).unwrap();
        bench.selected()
    };
    assert_eq!(after("select-touching", &[]), [0, 1, 2]);
    assert_eq!(after("select-connected", &[("same_kind", "true")]), [1]);
    assert_eq!(after("select-same-kind", &[]), [1, 5]);
    assert_eq!(after("select-same-colour", &[]), [1, 2]);
    assert_eq!(after("select-inverse", &[]), [0, 2, 3, 4, 5, 6]);
    assert_eq!(after("select-options", &[("by_edges", "true"), ("same_colour", "true")]), [1]);
    assert_eq!(after("select-touching", &[]), [1, 2], "the options stay");
    table.bench.select(&[0]);
    table.bench.run("select-same-plane");
    assert_eq!(table.now(), (vec![0, 3], vec![1], 0));
    table.bench.run("undo");
    assert_eq!(table.bench.selected(), [0], "selecting is a step");
}

#[test]
fn selecting_after_undo_keeps_what_was_undone() {
    let mut bench = Bench::new("2 24 0 0 0 1 0 0\n2 24 0 0 0 2 0 0");
    bench.select(&[1]);
    bench.run("delete");
    bench.run("undo");
    bench.run("select-next");
    bench.run("redo");
    assert_eq!(bench.text(), "2 24 0 0 0 1 0 0");
}
