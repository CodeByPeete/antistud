use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Document, Drawn, LineId, Meaning, Point, ShapeKind};
use viewport::Frame;

use crate::{Addition, Aim, Editor, Part, Unit, Viewing};

/// What a line below the views tells: where the pointer is, and what else is worth to know right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// The place under the pointer where something new would go, in the chosen unit.
    pub place: Option<[String; 3]>,
    /// Everything else, the most important first.
    pub notes: Vec<String>,
    /// How something goes on that was begun.
    pub guide: Vec<String>,
}

/// Steps below this are so small that numbers must not be tidied up.
const TINY: Decimal = Decimal::new(1, 3);

impl Status {
    /// The status for the view under the pointer, or for the one that was used last. `pointer` is measured in it, and
    /// `selected` is what [`selected`] tells, which only changes with the part.
    pub fn new(
        editor: &Editor,
        viewing: &Viewing,
        selected: Option<String>,
        frame: Option<&Frame>,
        pointer: Option<[f64; 2]>,
    ) -> Self {
        let mut notes = Vec::new();
        let measuring = "Draw or select a line on the picture whose real length you know";
        let measuring = viewing.measuring.map(|_| measuring.to_owned());
        let guide = [measuring, adding(viewing), adding_keys(viewing)].into_iter().flatten().collect();
        notes.extend(selected);
        if let Some((part, frame)) = editor.part().zip(frame) {
            notes.extend(selected_points(part, frame, viewing.unit));
        }
        notes.extend(filter(viewing).map(str::to_owned));
        if viewing.snap.steps().shift < TINY {
            notes.push("Steps below .001: numbers are not tidied up".to_owned());
        }
        if let Some(frame) = frame {
            notes.push(format!("{} %", rounded(frame.camera.scale / 10.0, 2)));
        }
        let place = frame.zip(pointer).map(|(frame, [x, y])| place(viewing, frame.unproject(x, y).0));
        Self { place, notes, guide }
    }
}

/// A place in the chosen unit, on the step before it.
fn place(viewing: &Viewing, place: [f64; 3]) -> [String; 3] {
    let step = viewing.snap.steps().shift.to_f64();
    place.map(|value| rounded((value - value % step) * viewing.unit.per_ldu(), 4))
}

fn rounded(value: f64, places: i32) -> String {
    Decimal::from_f64(value).round_places(places).stripped().to_string()
}

/// How many there are of something.
pub fn count(number: usize, word: &str) -> String {
    if number == 1 { format!("1 {word}") } else { format!("{number} {word}s") }
}

/// What a line of a part is called.
pub fn kind_name(meaning: &Meaning) -> &'static str {
    match meaning {
        Meaning::Reference(_) => "Subpart",
        Meaning::Backdrop(_) => "Picture",
        Meaning::Shape(shape) => match shape.kind() {
            ShapeKind::Line => "Line",
            ShapeKind::Triangle => "Triangle",
            ShapeKind::Quad => "Quad",
            ShapeKind::Conditional => "Conditional line",
            ShapeKind::Vertex => "Point",
            ShapeKind::Distance => "Distance",
            ShapeKind::Protractor => "Angle",
        },
        _ => "Text",
    }
}

/// The lines of a part by what they are, those with the most work in them first. Lines that draw nothing are left out.
pub fn overview(document: &Document) -> Vec<(&'static str, BTreeSet<LineId>)> {
    const ORDER: [&str; 8] = ["Quad", "Triangle", "Line", "Conditional line", "Subpart", "Point", "Distance", "Angle"];
    let mut found = ORDER.map(|name| (name, BTreeSet::new()));
    for line in document.lines().filter(|line| Drawn::of(line.meaning()).is_some()) {
        let name = kind_name(line.meaning());
        if let Some((_, lines)) = found.iter_mut().find(|(other, _)| *other == name) {
            lines.insert(line.id());
        }
    }
    found.into_iter().filter(|(_, lines)| !lines.is_empty()).collect()
}

/// What is selected, by kind. A single subpart comes with its name.
pub fn selected(part: &Part) -> Option<String> {
    let selection = part.selection();
    let mut names: Vec<(&str, usize)> = Vec::new();
    let mut file = None;
    if !selection.points.is_empty() {
        names.push(("Point", selection.points.len()));
    }
    for line in selection.lines.iter().filter_map(|id| part.document().line(*id)) {
        if let Meaning::Reference(reference) = line.meaning() {
            file = Some(&reference.name);
        }
        let name = kind_name(line.meaning());
        match names.iter_mut().find(|(other, _)| *other == name) {
            Some((_, number)) => *number += 1,
            None => names.push((name, 1)),
        }
    }
    if !selection.inside.is_empty() {
        names.push(("shape in subpart", selection.inside.len()));
    }
    let words = names.into_iter().map(|(name, number)| match (name, number, file) {
        ("Subpart", 1, Some(file)) => file.clone(),
        ("shape in subpart", 1, _) => String::from("1 shape in a subpart"),
        ("shape in subpart", _, _) => format!("{number} shapes in subparts"),
        _ => count(number, &name.to_lowercase()),
    });
    let words = words.collect::<Vec<_>>().join(", ");
    (!words.is_empty()).then_some(words)
}

/// Up to four selected points as they are on the screen, from top to bottom. The more there are, the fewer places.
fn selected_points(part: &Part, frame: &Frame, unit: Unit) -> Option<String> {
    let points = &part.selection().points;
    let places = match points.len() {
        1 => 4,
        2 => 2,
        3 => 1,
        4 => 0,
        _ => return None,
    };
    let mut points: Vec<_> = points.values().map(|point| (frame.project(point.real()), *point)).collect();
    points.sort_by(|(a, _), (b, _)| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    let written = |(_, point): (_, Point)| {
        let numbers = point.0.map(|value| rounded(value.to_f64() * unit.per_ldu(), places));
        format!("({})", numbers.join("; "))
    };
    Some(points.into_iter().map(written).collect::<Vec<_>>().join(" "))
}

/// What the selection leaves out, if somebody could wonder why.
const fn filter(viewing: &Viewing) -> Option<&'static str> {
    let kinds = viewing.kinds;
    match (viewing.aim, kinds.triangles, kinds.quads, kinds.lines, kinds.conditionals) {
        (Aim::Faces, true, false, ..) => Some("Only triangles can be selected. Escape allows quads too"),
        (Aim::Faces, false, true, ..) => Some("Only quads can be selected. Escape allows triangles too"),
        (Aim::Edges, _, _, true, false) => Some("Only lines can be selected. Escape allows conditional lines too"),
        (Aim::Edges, _, _, false, true) => Some("Only conditional lines can be selected. Escape allows lines too"),
        _ => None,
    }
}

/// Which keys help while something is added, except for what needs only one place.
fn adding_keys(viewing: &Viewing) -> Option<String> {
    let adding = viewing.adding.as_ref()?;
    let is_single = matches!(adding.what, Addition::Shape(ShapeKind::Vertex) | Addition::Subpart(_));
    (!is_single).then(|| "Shift starts at the nearest edge, Ctrl keeps the start".to_owned())
}

/// How long the line is that is being added.
fn adding(viewing: &Viewing) -> Option<String> {
    let adding = viewing.adding.as_ref()?;
    let (Addition::Shape(ShapeKind::Line | ShapeKind::Distance), [first], Some(next)) =
        (&adding.what, &adding.points[..], adding.next)
    else {
        return None;
    };
    let length = (next.real() - first.real()).length();
    Some(format!("{} LDU, {} mm", rounded(length, 4), rounded(length * Unit::Millimetres.per_ldu(), 2)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use tools::{Kinds, Selection, keyed};
    use viewport::Area;

    use super::*;
    use crate::{SnapSize, USUAL_SCALE, Viewpoint};

    const FRAME: Frame = Frame {
        camera: viewport::Camera { scale: USUAL_SCALE, ..viewport::Camera::FRONT },
        area: Area { x: 0.0, y: 0.0, width: 200.0, height: 100.0 },
    };

    fn notes(selection: Selection, change: impl FnOnce(&mut Viewing)) -> Vec<String> {
        let mut editor = Editor::new();
        let text = "3 16 0 0 0 1 0 0 0 1 0\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n2 24 0 0 0 1 0 0\n2 24 0 0 0 0 1 0";
        editor.open("a.dat", None, Document::parse(text));
        editor.select(selection).unwrap();
        let mut viewing = Viewing::default();
        viewing.eye_mut().look_from(Viewpoint::Front);
        change(&mut viewing);
        Status::new(&editor, &viewing, selected(editor.part().unwrap()), Some(&FRAME), None).notes
    }

    fn points(points: &[[&str; 3]]) -> Selection {
        let point = |numbers: &[&str; 3]| mesh::Vector(numbers.map(|number| number.parse().unwrap()));
        Selection { points: keyed(points.iter().map(point)), ..Selection::default() }
    }

    /// What `GuiStatusManager` of the original writes for the same points, apart from the zeros at the end.
    ///
    /// proves: RND-088
    #[test]
    fn selected_points_are_told_from_top_to_bottom_with_fewer_places_the_more_there_are() {
        let one = notes(points(&[["1.23456", "-2", "3.5"]]), |_| {});
        assert_eq!(one, ["1 point", "(1.2346; -2; 3.5)", "1 %"]);
        let two = notes(points(&[["1.236", "5", "0"], ["7", "-2", ".004"]]), |_| {});
        assert_eq!(two[1], "(7; -2; 0) (1.24; 5; 0)");
        let four = [["9.6", "0", "0"], ["1.4", "0", "0"], ["2", "-8", "0"], ["3", "4.1", "0"]];
        assert_eq!(notes(points(&four), |_| {})[1], "(2; -8; 0) (1; 0; 0) (10; 0; 0) (3; 4; 0)");
        assert_eq!(notes(points(&four), |viewing| viewing.unit = Unit::Millimetres)[1].split(' ').next(), Some("(1;"));
    }

    /// proves: RND-088
    #[test]
    fn selected_lines_are_counted_and_a_single_subpart_is_named() {
        let mut editor = Editor::new();
        editor.open(
            "a.dat",
            None,
            Document::parse("1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n2 24 0 0 0 1 0 0\n2 24 0 0 0 0 1 0"),
        );
        let lines = editor.part().unwrap().document().lines().map(|line| line.id()).collect();
        editor.select(Selection { lines, ..Selection::default() }).unwrap();
        assert_eq!(selected(editor.part().unwrap()).as_deref(), Some("stud.dat, 2 lines"));
    }

    /// proves: INT-109a INT-109b
    #[test]
    fn what_could_surprise_is_told() {
        let quads = notes(Selection::default(), |viewing| viewing.kinds = Kinds { triangles: false, ..Kinds::ALL });
        assert_eq!(quads[0], "Only quads can be selected. Escape allows triangles too");
        let tiny = notes(Selection::default(), |viewing| {
            viewing.snap.size = SnapSize::Fine;
            viewing.snap.steps[0].shift = Decimal::new(9, 4);
        });
        assert_eq!(tiny[0], "Steps below .001: numbers are not tidied up");
        assert_eq!(notes(Selection::default(), |viewing| viewing.snap.steps[1].shift = TINY).len(), 1);
    }

    #[test]
    fn the_place_is_on_the_step_before_the_pointer() {
        let mut viewing = Viewing::default();
        let place = |viewing: &Viewing| {
            Status::new(&Editor::new(), viewing, None, Some(&FRAME), Some([113.0, 38.0])).place.unwrap().join(" ")
        };
        viewing.snap.steps[1].shift = "0.5".parse().unwrap();
        assert_eq!(place(&viewing), "1 -1 0");
        viewing.unit = Unit::Millimetres;
        assert_eq!(place(&viewing), ".4 -.4 0");
    }
}
