use std::collections::BTreeSet;

use ldraw::{Colour, Point, Shape, ShapeKind};

use crate::draft::{Corner, Draft, ShapeId};
use crate::settings::settings;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

settings! {
    /// Turns the common side of two triangles, so that it joins their other corners.
    pub struct TurnDiagonal {}
}

/// Two triangles with a common side.
struct Pair {
    triangles: [ShapeId; 2],
    /// The outline of both, beginning at the corner that only the first one has.
    corners: [Corner; 4],
    points: [Point; 4],
}

fn pair(draft: &Draft, one: ShapeId, other: ShapeId) -> Option<Pair> {
    let (a, b) = (draft.get(one)?, draft.get(other)?);
    let is_alone = |of: &[Corner], than: &[Corner]| {
        let mut alone = (0..3).filter(|at| !than.contains(&of[*at]));
        alone.next().filter(|_| alone.next().is_none())
    };
    let (first, third) = (is_alone(a.corners(), b.corners())?, is_alone(b.corners(), a.corners())?);
    let of_a = |step: usize| (first + step) % 3;
    Some(Pair {
        triangles: [one, other],
        corners: [a.corners()[of_a(0)], a.corners()[of_a(1)], b.corners()[third], a.corners()[of_a(2)]],
        points: [
            a.shape.points()[of_a(0)],
            a.shape.points()[of_a(1)],
            b.shape.points()[third],
            a.shape.points()[of_a(2)],
        ],
    })
}

/// Turns the common side of two triangles. Conditional lines get the controls that belong to the new triangles.
fn turn(draft: &mut Draft, pair: &Pair) {
    let Some(colour) = draft.get(pair.triangles[0]).map(|piece| piece.shape.colour) else { return };
    let ([a, b, c, d], [first, second, third, fourth]) = (pair.corners, pair.points);
    for (id, corners) in pair.triangles.into_iter().zip([[first, second, third], [third, fourth, first]]) {
        draft.swap(id, [Shape::triangle(colour, corners)]);
    }
    for line in draft.lines_between([b, d], ShapeKind::Conditional) {
        let Some(colour) = draft.get(line).map(|piece| piece.shape.colour) else { continue };
        draft.change(line, Shape::conditional(colour, [first, third], [second, fourth]));
    }
    // At every outer side, the corner that its triangle had and the one that it has now.
    let sides = [([a, b], d, third), ([b, c], d, first), ([c, d], b, first), ([d, a], b, third)];
    for (side, before, now) in sides {
        for line in draft.lines_between(side, ShapeKind::Conditional) {
            let Some(piece) = draft.get(line) else { continue };
            let mut shape = piece.shape.clone();
            if let Some(at) = piece.corners()[2..].iter().position(|control| *control == before) {
                shape.points_mut()[2 + at] = now;
                draft.change(line, shape);
            }
        }
    }
}

impl Operation for TurnDiagonal {
    const ID: &'static str = "turn-diagonal";
    const TITLE: &'static str = "Turn diagonal";
    const SECTION: Section = Section::Faces;
    const FORMERLY: &'static [&'static str] = &["Flip/Rotate vertices"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let selected = draft.selected(input.selection);
        if selected.is_empty() {
            return Err(Refusal::NeedsSelection("two triangles with a common side".into()));
        }
        let kind = |id: &ShapeId| draft.get(*id).map(|piece| piece.shape.kind());
        let is_triangle = |id: &ShapeId| kind(id) == Some(ShapeKind::Triangle);
        let triangles: Vec<_> = selected.iter().copied().filter(is_triangle).collect();
        let colour = |id: ShapeId| draft.get(id).map(|piece| piece.shape.colour);
        // Among more than two triangles their colour tells which ones belong together.
        let belong = |one: ShapeId, other: ShapeId| {
            triangles.len() == 2 || colour(one) == colour(other) && colour(one) != Some(Colour::MAIN)
        };
        let mut paired = BTreeSet::new();
        let mut pairs = Vec::new();
        for one in &triangles {
            let free = triangles.iter().rev().filter(|other| ![*one, **other].iter().any(|id| paired.contains(id)));
            let mut found = free.filter(|other| belong(*one, **other)).filter_map(|other| pair(&draft, *one, *other));
            if let Some(pair) = found.next() {
                paired.extend(pair.triangles);
                pairs.push(pair);
            }
        }
        for pair in &pairs {
            turn(&mut draft, pair);
        }
        let mut turned = 0;
        for id in selected.iter().filter(|id| !paired.contains(*id)) {
            let Some(piece) = draft.get(*id).filter(|piece| !piece.is_changed()) else { continue };
            let mut shape = piece.shape.clone();
            let is_face = piece.is_face();
            let points = shape.points_mut();
            if is_face {
                points.rotate_right(1);
            } else if points.len() > 1 {
                points.swap(0, 1);
            }
            draft.swap(*id, [shape]);
            turned += 1;
        }
        let counts = vec![
            Count::new(pairs.len(), "diagonal turned", "diagonals turned"),
            Count::new(turned, "other shape begins at its next corner", "other shapes begin at their next corner"),
        ];
        Ok(Output { edit: draft.finish(input), select: Select::Added, counts, ..Output::default() })
    }
}
