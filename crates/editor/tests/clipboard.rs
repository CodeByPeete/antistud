//! Copying, pasting and deleting, as with the usual keys.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Bench, at};
use editor::{Clip, Problem, Request};
use mesh::Placement;
use tools::Selection;

const TEXT: &str =
    "0 title\n0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat\n2 24 0 0 0 10 0 0\n3 16 0 0 0 10 0 0 0 10 0";

fn bench(text: &str) -> Bench {
    Bench::new(text).with_file("box.dat", "0 BFC CERTIFY CCW\n4 16 0 0 0 5 0 0 5 5 0 0 5 0\n2 24 0 0 0 5 0 0")
}

/// proves: GEB-054 GEB-057
#[test]
fn what_is_copied_can_be_pasted_as_often_as_wanted() {
    let mut bench = bench(TEXT);
    bench.select(&[2, 3]);
    assert_eq!(bench.press("Ctrl+C"), "copy");
    let copied = "0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat\n2 24 0 0 0 10 0 0";
    assert_eq!(bench.run("copy").request, Some(Request::Copy(format!("{copied}\n"))));
    bench.editor.moves_neighbours = true;
    bench.press("Ctrl+V");
    assert_eq!(bench.text(), format!("{TEXT}\n{copied}"));
    assert_eq!((bench.selected(), bench.editor.moves_neighbours), (vec![6, 7], false), "they can be pulled off");
    bench.run("undo");
    assert_eq!(bench.text(), TEXT);
    bench.run("keep-neighbours");
    bench.editor.moves_neighbours = true;
    bench.viewing.kinds.lines = false;
    bench.press("Ctrl+V");
    assert!(bench.editor.moves_neighbours);
    assert_eq!(bench.text().lines().count(), 7, "kinds that can't be selected are left out");
    bench.run("select-nothing");
    assert_eq!(bench.run("copy").request, None);
    assert_eq!(bench.editor.run(&mut bench.viewing, "paste"), Err(Problem::NothingCopied));
}

/// proves: GEB-054
#[test]
fn shapes_count_if_all_their_points_do_and_subparts_give_theirs() {
    let mut bench = bench(TEXT);
    let box_ = bench.line(2);
    let selection = Selection { inside: [(box_, 0)].into(), ..Selection::default() };
    bench.editor.select(selection).unwrap();
    assert_eq!(bench.run("copy").request, Some(Request::Copy("4 16 0 0 0 5 0 0 5 5 0 0 5 0\n".into())));
    bench.select_points(&[at(0, 0, 0), at(10, 0, 0), at(7, 7, 7)]);
    let text = "2 24 0 0 0 10 0 0\n0 !LPE VERTEX 7 7 7\n";
    assert_eq!(bench.run("copy").request, Some(Request::Copy(text.into())));
}

/// proves: GEB-055
#[test]
fn measures_tell_other_programs_what_they_show() {
    let mut bench = Bench::new("0 !LPE DISTANCE 24 1 2 3 1 5 7\n0 !LPE PROTRACTOR 24 0 0 0 1 0 0 0 2 0");
    bench.select(&[0, 1]);
    let turned = mesh::Matrix::from_columns([at(0, 1, 0), at(-1, 0, 0), at(0, 0, 1)]);
    bench.editor.set_pivot(Some(Placement { matrix: turned, offset: at(0, 0, 0) })).unwrap();
    let mut notes = |bench: &mut Bench| {
        let Some(Request::Copy(text)) = bench.run("copy").request else { panic!("a text") };
        text.lines().filter(|line| line.starts_with("0 //~")).map(str::to_owned).collect::<Vec<_>>()
    };
    let angle = "0 //~  ANGLE: 90 LENGTH: 2";
    assert_eq!(notes(&mut bench), ["0 //~  DIST: 5 DX: -3 DY: 0 DZ: -4", angle], "along the handles");
    bench.run("global-axes");
    assert_eq!(notes(&mut bench), ["0 //~  DIST: 5 DX: 0 DY: -3 DZ: -4", angle]);
    let Some(Request::Copy(text)) = bench.run("copy").request else { panic!("a text") };
    let clip = Clip::read(&text).unwrap();
    bench.editor.paste(&clip, &bench.viewing).unwrap();
    assert_eq!(bench.text().lines().count(), 4, "the notes don't come back");
}

/// proves: GEA-197 WRK-114
#[test]
fn a_single_point_is_copied_as_coordinates() {
    let mut bench = Bench::new(TEXT);
    bench.select_points(&[at(10, 0, 0)]);
    bench.run("copy");
    let point = bench.editor.clip().point();
    assert_eq!(point, Some(at(10, 0, 0)));
    bench.select_points(&[at(0, 10, 0)]);
    let by = Placement::at(point.unwrap() - at(0, 10, 0));
    bench.editor.moves_neighbours = true;
    bench.editor.transform(&by, decimal::Tidy::Usual).unwrap();
    assert!(!bench.text().contains("3 16"), "on the other point nothing is left of the triangle");
    bench.run("undo");
    bench.select(&[3]);
    bench.run("copy");
    assert_eq!(bench.editor.clip().point(), None);
    assert_eq!(Clip::read("0 !LPE VERTEX 1 2 3\n").unwrap().point(), Some(at(1, 2, 3)));
}

/// proves: GEA-064 GEA-064a GEA-074
#[test]
fn deleting_and_cutting_take_the_same() {
    for id in ["delete", "cut"] {
        let mut bench = bench(TEXT);
        bench.select(&[2]);
        bench.run(id);
        assert_eq!(bench.text(), "0 title\n2 24 0 0 0 10 0 0\n3 16 0 0 0 10 0 0 0 10 0", "with the line before it");
        bench.run("undo");
        bench.select_points(&[at(0, 0, 0), at(10, 0, 0)]);
        bench.run(id);
        assert!(!bench.text().contains("2 24") && bench.text().contains("3 16"), "a shape with all its points");
        bench.run("undo");
        bench.select_points(&[at(0, 10, 0)]);
        bench.editor.moves_neighbours = true;
        bench.run(id);
        assert!(bench.text().contains("2 24") && !bench.text().contains("3 16"), "one point is enough for neighbours");
    }
    let far = "0 BFC INVERTNEXT\n2 24 0 0 0 1 0 0\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat";
    let mut bench = Bench::new(far);
    bench.select(&[2]);
    bench.press("Delete");
    assert_eq!(bench.text(), "0 BFC INVERTNEXT\n2 24 0 0 0 1 0 0", "a line that belongs to nothing stays");
}

/// proves: GEA-074 INT-191a GEB-061
#[test]
fn neighbours_follow_or_stay() {
    let mut bench = Bench::new(TEXT);
    bench.select(&[3]);
    let by = Placement::at(at(0, 0, 1));
    bench.press("B");
    assert_eq!(bench.is_on("move-neighbours"), Some(true));
    bench.editor.transform(&by, decimal::Tidy::Usual).unwrap();
    assert!(bench.text().ends_with("2 24 0 0 1 10 0 1\n3 16 0 0 1 10 0 1 0 10 0"), "{}", bench.text());
    bench.run("undo");
    bench.press("B");
    bench.editor.transform(&by, decimal::Tidy::Usual).unwrap();
    assert!(bench.text().ends_with("2 24 0 0 1 10 0 1\n3 16 0 0 0 10 0 0 0 10 0"), "{}", bench.text());
    bench.run("undo");
    bench.press("B");
    bench.editor.transform_copy(&by, decimal::Tidy::Usual).unwrap();
    assert_eq!(bench.text(), format!("{TEXT}\n2 24 0 0 1 10 0 1"), "copies come off");
}
