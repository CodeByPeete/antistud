use std::collections::{BTreeMap, HashMap};

use ldraw::{Change, Colour, Edit, Point, Shape, ShapeKind};
use mesh::crossing::{length_over, sides};
use mesh::{Divided, Division, Join, Vector};

use crate::settings::settings;
use crate::sound::{rounded_point, sound};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

/// How far a point of the outline may be from the plane of the others.
const FLAT: f64 = 1e-3;
/// How much of a coloured line has to be in an area to colour it.
const TOUCHES: f64 = 1e-2;
/// Places of new coordinates.
const PLACES: i32 = 6;

settings! {
    /// Fills a flat outline with triangles: the selected edges are the outline, and also divide it. Selected lines of
    /// any other colour give their colour to the area they are in.
    pub struct Pattern {}
}

impl Operation for Pattern {
    const ID: &'static str = "pattern";
    const TITLE: &'static str = "Pattern from lines";
    const SECTION: Section = Section::Make;
    const FORMERLY: &'static [&'static str] = &["Lines2Pattern"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut outline: Vec<[Point; 2]> = Vec::new();
        let mut colours: Vec<(Colour, [Vector; 2])> = Vec::new();
        for (_, shape) in input.selected_shapes() {
            match (shape.kind(), shape.points()) {
                (ShapeKind::Line, [a, b]) if shape.colour != Colour::EDGE => {
                    colours.push((shape.colour, [a.real(), b.real()]));
                }
                (ShapeKind::Line | ShapeKind::Triangle | ShapeKind::Quad, points) => outline.extend(sides(points)),
                _ => {}
            }
        }
        if outline.is_empty() {
            return Err(Refusal::NeedsSelection("the edges of an outline".into()));
        }
        let front = front(&outline)?;
        let mut division = Division::new(front, &[]).ok_or(NO_AREA)?;
        outline.into_iter().for_each(|ends| division.line(ends));
        let divided = division.divide(Join::Nearest);
        let mut uses = vec![0; divided.points.len()];
        divided.lines.iter().flatten().for_each(|point| uses[*point] += 1);
        if uses.contains(&1) {
            return Err(Refusal::Impossible("The outline has an open end".into()));
        }
        let areas = areas(&divided);
        let triangles = areas.iter().flat_map(|area| {
            let colour = colour(area, &colours);
            area.iter().map(move |corners| Shape::triangle(colour, corners.map(|corner| rounded_point(corner, PLACES))))
        });
        let texts: Vec<String> = triangles.filter_map(sound).map(|shape| shape.to_string()).collect();
        if texts.is_empty() {
            return Err(NO_AREA);
        }
        let counts = vec![Count::new(texts.len(), "triangle", "triangles")];
        let edit = Edit { changes: vec![Change::Insert(input.place, texts)] };
        Ok(Output { edit, select: Select::Added, counts, ..Output::default() })
    }
}

const NO_AREA: Refusal = Refusal::Impossible(std::borrow::Cow::Borrowed("The outline has no area"));

/// The direction of the front of a flat outline.
fn front(outline: &[[Point; 2]]) -> Result<Vector, Refusal> {
    let mut points: Vec<Vector> = outline.iter().flatten().map(|point| point.real()).collect();
    points.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let first = points[0];
    let along = points.iter().find_map(|point| (*point - first).unit()).ok_or(NO_AREA)?;
    // The first three points say which side is the front, the one farthest beside the others in which direction it is.
    let mut fronts: Vec<Vector> = points.iter().map(|point| (*point - first).cross(along)).collect();
    fronts.retain(|front| front.length() > FLAT);
    let farthest = fronts.iter().max_by(|a, b| a.length().total_cmp(&b.length())).ok_or(NO_AREA)?;
    let front = (*farthest * farthest.dot(fronts[0])).unit().ok_or(NO_AREA)?;
    match points.iter().all(|point| (*point - first).dot(front).abs() <= FLAT) {
        true => Ok(front),
        false => Err(Refusal::Impossible("The outline isn't flat".into())),
    }
}

/// The triangles inside of the outline, one list for each area that lines enclose.
fn areas(divided: &Divided) -> Vec<Vec<[Point; 3]>> {
    let mut beside: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
    for (at, corners) in divided.triangles.iter().enumerate() {
        for [a, b] in sides(corners) {
            beside.entry([a.min(b), a.max(b)]).or_default().push(at);
        }
    }
    beside.retain(|side, _| !divided.lines.contains(side));
    let mut is_done = vec![false; divided.triangles.len()];
    let mut areas = Vec::new();
    for first in 0..divided.triangles.len() {
        if std::mem::replace(&mut is_done[first], true) {
            continue;
        }
        let mut area = vec![first];
        let mut is_closed = true;
        let mut at = 0;
        while let Some(triangle) = area.get(at) {
            for [a, b] in sides(&divided.triangles[*triangle]) {
                let Some(both) = beside.get(&[a.min(b), a.max(b)]) else { continue };
                // Without a neighbour there this is the end of everything, but no line is there.
                is_closed &= both.len() > 1;
                for other in both {
                    if !std::mem::replace(&mut is_done[*other], true) {
                        area.push(*other);
                    }
                }
            }
            at += 1;
        }
        if is_closed {
            areas.push(area.into_iter().map(|at| divided.triangles[at].map(|corner| divided.points[corner])).collect());
        }
    }
    areas
}

/// The colour of the lines that run through an area; the one with the longest lines if there are several.
fn colour(area: &[[Point; 3]], lines: &[(Colour, [Vector; 2])]) -> Colour {
    let mut lengths: BTreeMap<String, (f64, Colour)> = BTreeMap::new();
    for (colour, ends) in lines {
        let length: f64 = area.iter().map(|corners| length_over(*ends, corners.map(Vector::real))).sum();
        lengths.entry(colour.to_string()).or_insert((0.0, *colour)).0 += length;
    }
    let most = lengths.into_values().filter(|(length, _)| *length > TOUCHES).max_by(|a, b| a.0.total_cmp(&b.0));
    most.map_or(Colour::MAIN, |(_, colour)| colour)
}
