use std::collections::{BTreeMap, HashMap};

use ldraw::{Colour, Point, Shape, ShapeKind};
use mesh::crossing::{length_over, sides};
use mesh::{Divided, Join, Vector, divide};

use crate::crossing::finished;
use crate::groups::groups;
use crate::settings::settings;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

/// How far a point of the outline may be from the plane of the others.
const FLAT: f64 = 1e-3;
/// How much of a coloured line has to be in an area to colour it.
const TOUCHES: f64 = 1e-2;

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
        let divided = divide(plane(&outline)?, &[], outline, Join::Nearest).ok_or(NO_AREA)?;
        let mut uses = vec![0; divided.points.len()];
        divided.lines.iter().flatten().for_each(|point| uses[*point] += 1);
        if uses.contains(&1) {
            return Err(Refusal::Impossible("The outline has an open end".into()));
        }
        let triangles = areas(&divided).into_iter().flat_map(|area| {
            let colour = colour(&area, &colours);
            area.into_iter().filter_map(move |corners| finished(Shape::triangle(colour, corners)))
        });
        let triangles: Vec<Shape> = triangles.collect();
        if triangles.is_empty() {
            return Err(NO_AREA);
        }
        let counts = vec![Count::new(triangles.len(), "triangle", "triangles")];
        Ok(Output { select: Select::Added, counts, ..Output::replacing([], input.place, &triangles) })
    }
}

const NO_AREA: Refusal = Refusal::Impossible(std::borrow::Cow::Borrowed("The outline has no area"));

/// The direction of the front of a flat outline.
fn plane(outline: &[[Point; 2]]) -> Result<Vector, Refusal> {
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
    // The sides of a triangle that aren't given lines.
    let open = |triangle: usize| {
        let pairs = sides(&divided.triangles[triangle]).map(|[a, b]| [a.min(b), a.max(b)]);
        pairs.filter(|side| !divided.lines.contains(side)).collect::<Vec<_>>()
    };
    for triangle in 0..divided.triangles.len() {
        open(triangle).into_iter().for_each(|side| beside.entry(side).or_default().push(triangle));
    }
    let mut areas = groups(divided.triangles.len(), |triangle| {
        open(triangle).iter().flat_map(|side| &beside[side]).copied().collect::<Vec<_>>()
    });
    // Without a neighbour at an open side this is the end of everything, and outside of the outline.
    areas.retain(|area| area.iter().flat_map(|triangle| open(*triangle)).all(|side| beside[&side].len() > 1));
    let corners = |triangle: usize| divided.triangles[triangle].map(|corner| divided.points[corner]);
    areas.into_iter().map(|area| area.into_iter().map(corners).collect()).collect()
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
