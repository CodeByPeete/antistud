use decimal::Decimal;
use dioxus::prelude::*;
use editor::{Editor, Measured, NarrowPlace, Part, Problem, kind_name, selected};
use ldraw::{Backdrop, Colour, LineId, Meaning, Point, Reference, Shape, ShapeKind};
use tools::{Selection, measure};

use crate::app::{App, Shelf, use_app, use_viewing};
use crate::controls::{Given, Icon, IconButton, Input, Number, Row, Switch, number};
use crate::views::Canvas;

/// The letters of the axes.
const AXES: [&str; 3] = ["X", "Y", "Z"];

/// What is selected, with everything that can be typed about it. Without a selection, what the part is made of.
#[component]
pub fn SelectionPanel() -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let measuring = use_viewing(|viewing| viewing.measuring);
    let Some(part) = editor.part() else { return rsx! { p { class: "note", "Open a part to begin." } } };
    if measuring().is_some() {
        return rsx! { Measuring { measured: editor.measured(&app.viewing.peek()) } };
    }
    if part.selection().is_empty() {
        return rsx! { Overview {} };
    }
    if part.selection().is_one_point() {
        return rsx! { OnePoint {} Neighbours {} AlsoSelect {} };
    }
    let only = part.selection().single().and_then(|id| part.document().line(id));
    let Some(line) = only else {
        return rsx! {
            h3 { {selected(part)} }
            if part.selection().points.is_empty() {
                ColourRow { colours: colours(part) }
            }
            Centre {}
            Neighbours {}
            Actions {}
            AlsoSelect {}
        };
    };
    let (id, position) = (line.id(), part.document().position(line.id()).unwrap_or_default() + 1);
    let kind = kind_name(line.meaning());
    let details = match line.meaning() {
        Meaning::Shape(shape) => rsx! {
            ColourRow { colours: colours(part) }
            Corners { line: id, shape: (**shape).clone() }
            Neighbours {}
            Actions {}
        },
        Meaning::Reference(reference) => rsx! {
            ColourRow { colours: colours(part) }
            PlaceOf { line: id, reference: (**reference).clone() }
            Actions {}
        },
        Meaning::Backdrop(picture) => rsx! { Picture { picture: (**picture).clone() } },
        _ => rsx! {},
    };
    rsx! {
        div { class: "heading",
            h3 { "{kind}, line {position}" }
            IconButton { icon: "previous", label: "Previous line", onclick: move |()| app.run("select-previous") }
            IconButton { icon: "next", label: "Next line", onclick: move |()| app.run("select-next") }
        }
        {details}
        p { class: "source", "{line.text()}" }
        if !matches!(line.meaning(), Meaning::Backdrop(_)) {
            AlsoSelect {}
        }
    }
}

/// What the part is made of and how large it is.
#[component]
fn Overview() -> Element {
    let app = use_app();
    let canvas = use_context::<Canvas>();
    let kinds =
        use_memo(move || app.editor.read().part().map(|part| part.contents().kinds.clone()).unwrap_or_default());
    let size = use_memo(move || canvas.size());
    let hidden = use_memo(move || app.editor.read().part().map_or(0, |part| part.hidden().len()));
    let studs = |size: f64, whole: f64, word: &str| {
        let number = Decimal::from_f64(size / whole).round_places(2).stripped();
        if number == Decimal::ONE { format!("1 {word}") } else { format!("{number} {word}s") }
    };
    let kinds = kinds.read();
    rsx! {
        h3 { "This part" }
        div { class: "shares",
            for (name, lines) in kinds.iter() {
                i { key: "{name}", style: "flex: {lines.len()}" }
            }
        }
        for (at, (name, lines)) in kinds.iter().enumerate() {
            button {
                key: "{name}",
                class: "row",
                title: "Select them",
                onclick: {
                    let lines = lines.clone();
                    move |_| {
                        let lines = lines.iter().copied().collect();
                        app.change(|editor| editor.select(Selection { lines, ..Selection::default() }));
                    }
                },
                i { class: "dot o{at}" }
                span { "{name}s" }
                small { "{lines.len()}" }
            }
        }
        if hidden() > 0 {
            Row { icon: "eye", text: "Show what is hidden", note: "{hidden}", onclick: move |()| app.run("show-all") }
        }
        if let Some([width, height, depth]) = size() {
            h3 { "Size" }
            for (name, size, note) in [
                ("Width", width, studs(width, 20.0, "stud")),
                ("Height", height, studs(height, 8.0, "plate")),
                ("Depth", depth, studs(depth, 20.0, "stud")),
            ] {
                div { key: "{name}", class: "row",
                    span { "{name}" }
                    small { "{note}" }
                    b { class: "number", {Decimal::from_f64(size).round_places(3).stripped().to_string()} }
                }
            }
        }
    }
}

/// The colours of what is selected.
fn colours(part: &Part) -> Vec<Colour> {
    let lines = part.selection().lines.iter().filter_map(|id| part.document().line(*id));
    let colours = lines.filter_map(|line| match line.meaning() {
        Meaning::Shape(shape) => Some(shape.colour),
        Meaning::Reference(reference) => Some(reference.colour),
        _ => None,
    });
    let mut found = Vec::new();
    for colour in colours {
        if !found.contains(&colour) {
            found.push(colour);
        }
    }
    found
}

fn show_colours(mut app: App) {
    app.shelf.set(Shelf::Colours);
    app.viewing.with_mut(|viewing| (viewing.places.left, viewing.places.narrow) = (true, NarrowPlace::Library));
}

/// Which colour the selection has.
#[component]
fn ColourRow(colours: Vec<Colour>) -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let main = use_viewing(|viewing| viewing.main);
    let [colour] = colours[..] else {
        return if colours.is_empty() {
            rsx! {}
        } else {
            rsx! { button { class: "row", title: "Show all colours", onclick: move |_| show_colours(app), span { "Several colours" } } }
        };
    };
    let palette = editor.palette();
    let name = match colour {
        Colour::MAIN => "Main colour".to_owned(),
        Colour::EDGE => "Edge colour".to_owned(),
        Colour::Code(code) => {
            palette.get(code).map_or_else(|| format!("Colour {code}"), |paint| paint.name.replace('_', " "))
        }
        other => other.to_string(),
    };
    let shown = match colour {
        Colour::MAIN => palette.surface(main()),
        Colour::EDGE => palette.get(16).map(|paint| [paint.edge[0], paint.edge[1], paint.edge[2], 255]),
        other => palette.surface(other),
    };
    let [red, green, blue, _] = shown.unwrap_or([128; 4]);
    rsx! {
        button { class: "row", title: "Show all colours", onclick: move |_| show_colours(app),
            i { class: "chip", style: "background: rgb({red} {green} {blue})" }
            span { "{name}" }
            if let Colour::Code(code) = colour {
                small { "{code}" }
            }
        }
    }
}

/// The points of a shape, and how long or wide it is if it measures something.
#[component]
fn Corners(line: LineId, shape: Shape) -> Element {
    let app = use_app();
    let step = use_viewing(|viewing| viewing.snap.steps().shift);
    let mut locked = use_signal(|| false);
    let angle = measure::angle(&shape).map(|angle| Decimal::from_f64(angle).round_places(4));
    let length =
        measure::length(&shape).filter(|_| matches!(shape.kind(), ShapeKind::Distance | ShapeKind::Protractor));
    let place = move |at: usize, axis: usize, given: Given| {
        let Some(value) = number(app, &given.text) else { return };
        app.change(|editor| {
            let mut point = corner(editor, line, at)?;
            point[axis] = value;
            editor.set_point(&app.viewing.peek(), line, at, point, given.step)
        });
    };
    rsx! {
        div { class: "field",
            div { class: "coordinates",
                i {}
                for axis in AXES {
                    span { class: "axis {axis.to_lowercase()}", "{axis}" }
                }
                for (at, point) in shape.points().iter().enumerate() {
                    small { "{at + 1}" }
                    for (axis, value) in point.0.into_iter().enumerate() {
                        Input {
                            key: "{at}-{axis}",
                            label: format!("{} of point {}", AXES[axis], at + 1),
                            value: value.to_string(),
                            step: step(),
                            onchange: move |given| place(at, axis, given),
                        }
                    }
                }
            }
        }
        if let Some(length) = length {
            Number {
                label: "Length",
                note: format!("{} mm", measure::Lengths::from_ldu(length).mm.round_places(3).stripped()),
                value: length.round_places(8).stripped(),
                step: step(),
                onchange: move |(value, step)| {
                    app.change(|editor| editor.set_length(&app.viewing.peek(), line, value, step));
                },
            }
        }
        if let Some(angle) = angle {
            Number {
                label: "Angle",
                note: "°",
                value: angle.stripped(),
                step: Decimal::ONE,
                onchange: move |(value, step)| {
                    app.change(|editor| editor.set_angle(&app.viewing.peek(), line, value, locked(), step));
                },
            }
            Switch { label: "Keep the other angle", on: locked(), onchange: move |on| locked.set(on) }
        }
    }
}

/// A point of a shape as it is now.
fn corner(editor: &Editor, line: LineId, at: usize) -> Result<Point, Problem> {
    let line = editor.part().and_then(|part| part.document().line(line));
    match line.map(|line| line.meaning()) {
        Some(Meaning::Shape(shape)) => shape.points().get(at).copied().ok_or(Problem::NothingSelected),
        _ => Err(Problem::NothingSelected),
    }
}

/// Where a subpart is and how it is turned and stretched.
#[component]
fn PlaceOf(line: LineId, reference: Reference) -> Element {
    let app = use_app();
    let step = use_viewing(|viewing| viewing.snap.steps().shift);
    let placement = reference.placement;
    let change = move |change: &dyn Fn(&mut mesh::Placement<Decimal>, Decimal), given: Given| {
        let Some(value) = number(app, &given.text) else { return };
        let mut placement = placement;
        change(&mut placement, value);
        app.change(|editor| editor.set_placement(line, &placement, given.step));
    };
    rsx! {
        div { class: "row", Icon { name: "subpart" } span { "{reference.name}" } }
        div { class: "field",
            label { "Position" }
            div { class: "xyz",
                for (at, axis) in AXES.into_iter().enumerate() {
                    Input {
                        key: "{axis}",
                        axis,
                        value: placement.offset[at].to_string(),
                        step: step(),
                        onchange: move |given| change(&|placement, value| placement.offset[at] = value, given),
                    }
                }
            }
            label { "Matrix" }
            div { class: "xyz",
                for at in 0..9 {
                    Input {
                        key: "{at}",
                        label: format!("Matrix {} {}", at / 3 + 1, at % 3 + 1),
                        value: placement.matrix.0[at / 3][at % 3].to_string(),
                        step: Decimal::new(1, 1),
                        onchange: move |given| {
                            change(&|placement, value| placement.matrix.0[at / 3][at % 3] = value, given);
                        },
                    }
                }
            }
        }
    }
}

/// The one point that is selected. Typing moves it in every line that uses it.
#[component]
fn OnePoint() -> Element {
    let app = use_app();
    let step = use_viewing(|viewing| viewing.snap.steps().shift);
    // Where it should go although there is another point already.
    let mut taken = use_signal(|| None::<Point>);
    let point = use_memo(move || app.editor.read().middle());
    let move_to = use_callback(move |to: Point| {
        if app.editor.peek().has_point(to) {
            taken.set(Some(to));
        } else {
            taken.set(None);
            app.change(|editor| editor.move_point(to));
        }
    });
    let place = move |axis: usize, given: Given| {
        if let Some(value) = number(app, &given.text) {
            let mut to = *point.peek();
            to[axis] = value;
            move_to.call(to);
        }
    };
    rsx! {
        h3 { "Point" }
        div { class: "field",
            div { class: "xyz",
                for (at, axis) in AXES.into_iter().enumerate() {
                    Input {
                        key: "{axis}",
                        axis,
                        value: point.read()[at].to_string(),
                        step: step(),
                        onchange: move |given| place(at, given),
                    }
                }
            }
        }
        if let Some(to) = taken() {
            div { class: "field",
                p { class: "result", "There is another point already." }
                button {
                    class: "apply",
                    onclick: move |_| {
                        taken.set(None);
                        app.change(|editor| editor.move_point(to));
                    },
                    "Join both points"
                }
            }
        }
        div { class: "actions",
            button { onclick: move |_| app.run("round"),
                Icon { name: "round" }
                "Round"
            }
            button { onclick: move |_| app.run("copy"),
                Icon { name: "duplicate" }
                "Copy"
            }
            button {
                title: "Put it where the copied point is",
                disabled: app.editor.read().clip().point().is_none(),
                onclick: move |_| {
                    let copied = app.editor.peek().clip().point();
                    if let Some(to) = copied {
                        move_to.call(to);
                    }
                },
                Icon { name: "point" }
                "Paste"
            }
            button { onclick: move |_| app.run("delete"),
                Icon { name: "delete" }
                "Delete"
            }
        }
    }
}

/// The middle of what is selected. Typing moves everything there.
#[component]
fn Centre() -> Element {
    let app = use_app();
    let step = use_viewing(|viewing| viewing.snap.steps().shift);
    let middle = use_memo(move || app.editor.read().middle());
    let place = move |axis: usize, given: Given| {
        let Some(value) = number(app, &given.text) else { return };
        let mut by = Point::ZERO;
        by[axis] = value - middle.peek()[axis];
        app.change(|editor| editor.transform(&mesh::Placement::at(by), &app.viewing.peek()));
    };
    rsx! {
        div { class: "field",
            label { "Centre" }
            div { class: "xyz",
                for (at, axis) in AXES.into_iter().enumerate() {
                    Input {
                        key: "{axis}",
                        axis,
                        value: middle.read()[at].round_places(6).stripped().to_string(),
                        step: step(),
                        onchange: move |given| place(at, given),
                    }
                }
            }
        }
    }
}

#[component]
fn Neighbours() -> Element {
    let mut app = use_app();
    rsx! {
        Switch {
            label: "Move neighbours too",
            on: app.viewing.read().handling.takes_neighbours,
            onchange: move |on| app.viewing.write().handling.takes_neighbours = on,
        }
    }
}

/// What is done most often with a selection.
#[component]
fn Actions() -> Element {
    let app = use_app();
    let actions = [("duplicate", "Duplicate"), ("flip", "Flip"), ("hide", "Hide"), ("delete", "Delete")];
    rsx! {
        div { class: "actions",
            for (id, name) in actions {
                button { key: "{id}", onclick: move |_| app.run(id),
                    Icon { name: id }
                    "{name}"
                }
            }
        }
    }
}

/// Ways to select more.
#[component]
fn AlsoSelect() -> Element {
    let app = use_app();
    let ways = [
        ("select-touching", "merge", "Touching"),
        ("select-same-plane", "slant", "Same plane"),
        ("select-same-colour", "colour", "Same colour"),
        ("select-same-kind", "duplicate", "Same kind"),
        ("select-inverse", "swap", "Everything else"),
    ];
    rsx! {
        h3 { "Also select" }
        for (id, icon, text) in ways {
            Row { key: "{id}", icon, text, onclick: move |()| app.run(id) }
        }
    }
}

/// A picture to draw over.
#[component]
fn Picture(picture: Backdrop) -> Element {
    let app = use_app();
    let step = use_viewing(|viewing| viewing.snap.steps().shift);
    let count = app.editor.read().pictures().count();
    let change = move |change: &dyn Fn(&mut Backdrop, Decimal), given: Given| {
        if let Some(value) = number(app, &given.text) {
            app.change(|editor| editor.change_picture(given.step, |picture| change(picture, value)));
        }
    };
    let fields = |label: &'static str, places: Vec<(usize, &'static str)>, values: Vec<Decimal>, step: Decimal| {
        (label, places.into_iter().zip(values).collect::<Vec<_>>(), step)
    };
    let (origin, angles, scale) = (picture.origin.0, picture.angles.0, picture.scale);
    let groups = [
        fields("Position", vec![(0, "X"), (1, "Y"), (2, "Z")], origin.to_vec(), step()),
        // The first angle turns around y and the second around x.
        fields("Turned around", vec![(3, "Y"), (4, "X"), (5, "Z")], angles.to_vec(), Decimal::ONE),
        fields("Half of the size", vec![(6, "X"), (7, "Y")], scale.to_vec(), Decimal::ONE),
    ];
    rsx! {
        div { class: "field",
            label { "File" }
            Input {
                label: "File of the picture",
                value: picture.path.clone(),
                onchange: move |given: Given| {
                    app.change(|editor| editor.change_picture(given.step, |picture| picture.path = given.text));
                },
            }
            for (label, places, step) in groups {
                label { "{label}" }
                div { class: "xyz",
                    for ((place, axis), value) in places {
                        Input {
                            key: "{place}",
                            label: "{label} {axis}",
                            axis,
                            value: value.to_string(),
                            step,
                            onchange: move |given| {
                                change(
                                    &|picture, value| match place {
                                        0..3 => picture.origin[place] = value,
                                        3..6 => picture.angles[place - 3] = value,
                                        _ => picture.scale[place - 6] = value,
                                    },
                                    given,
                                );
                            },
                        }
                    }
                }
            }
        }
        Row { icon: "open", text: "Choose its file", onclick: move |()| app.run("choose-picture") }
        Row { icon: "eye", text: "Look straight at it", onclick: move |()| app.run("face-picture") }
        Row { icon: "distance", text: "Set its size by a length", onclick: move |()| app.run("measure-picture") }
        if count > 1 {
            Row { icon: "picture", text: "Next picture", onclick: move |()| app.run("next-picture") }
        }
        Row { icon: "delete", text: "Delete", onclick: move |()| app.run("delete") }
    }
}

/// Asks how long the line really is that was drawn or selected on a picture.
#[component]
fn Measuring(measured: Option<Measured>) -> Element {
    let mut app = use_app();
    let mut length = use_signal(|| None::<Decimal>);
    let mut leave = move || {
        length.set(None);
        app.viewing.with_mut(|viewing| viewing.measuring = None);
    };
    let Some(measured) = measured else {
        return rsx! {
            h3 { "Size of the picture" }
            p { class: "note", "Draw or select a line on the picture whose real length you know." }
            Row { icon: "back", text: "Cancel", onclick: move |()| leave() }
        };
    };
    let [from, to] = measured.ends;
    let now = length().unwrap_or_else(|| (to - from).length().round_places(4));
    let lengths = measure::Lengths::from_ldu(now);
    let convert = |unit: usize, value| match unit {
        0 => measure::Lengths::from_ldu(value),
        1 => measure::Lengths::from_mm(value),
        2 => measure::Lengths::from_studs(value),
        _ => measure::Lengths::from_inches(value),
    };
    let units =
        [("LDU", lengths.ldu), ("Millimetres", lengths.mm), ("Studs", lengths.studs), ("Inches", lengths.inches)];
    rsx! {
        h3 { "Real length of this line" }
        for (unit, (label, value)) in units.into_iter().enumerate() {
            Number {
                key: "{label}",
                label,
                value: value.round_places(8).stripped(),
                step: Decimal::ONE,
                onchange: move |(value, _)| length.set(Some(convert(unit, value).ldu)),
            }
        }
        div { class: "field",
            button {
                class: "apply",
                onclick: move |_| {
                    app.change(|editor| editor.calibrate(measured, now));
                    leave();
                },
                "Set the size of the picture"
            }
        }
        Row {
            icon: "back",
            text: "Cancel",
            onclick: move |()| {
                app.change(|editor| editor.select_line(measured.picture));
                leave();
            },
        }
    }
}
