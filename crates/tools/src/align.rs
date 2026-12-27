use std::collections::BTreeMap;

use decimal::Decimal;
use ldraw::{Change, Edit, LineId, Meaning, Point, Reference};
use mesh::{Placement, VertexKey};

use crate::grip::{Grip, ends};
use crate::settings::{Axes, Kind, Start, Unit, choice, settings};
use crate::sound::sound;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

const VIEW_HELP: &str = "Left, right, top and bottom are meant as seen from here.";
const TOGETHER_HELP: &str = "Selected shapes that share a point move as one, and others that share a point follow.";

choice! {
    /// The side of things that is lined up.
    pub enum Side {
        /// Their left ends.
        Left = "left", "Left edges";
        /// Their middles from left to right.
        Centre = "centre", "Centres, left to right";
        /// Their right ends.
        Right = "right", "Right edges";
        /// Their upper ends.
        Top = "top", "Top edges";
        /// Their middles from top to bottom.
        Middle = "middle", "Middles, top to bottom";
        /// Their lower ends.
        Bottom = "bottom", "Bottom edges";
    }
}

choice! {
    /// What gets the same distance.
    pub enum Spacing {
        /// The left ends.
        Left = "left", "Left edges";
        /// The middles from left to right.
        Centre = "centre", "Centres, left to right";
        /// The right ends.
        Right = "right", "Right edges";
        /// The room between them from left to right.
        Across = "across", "Gaps, left to right";
        /// The upper ends.
        Top = "top", "Top edges";
        /// The middles from top to bottom.
        Middle = "middle", "Middles, top to bottom";
        /// The lower ends.
        Bottom = "bottom", "Bottom edges";
        /// The room between them from top to bottom.
        Down = "down", "Gaps, top to bottom";
    }
}

settings! {
    /// Moves things so that one side of them is on one line.
    pub struct Align {
        /// Which side.
        side: Side = Side::Left, "Line up", Side::KIND, "";
        /// From where it is seen.
        view: Placement<Decimal> = Placement::IDENTITY, "Seen from", Kind::Frame, VIEW_HELP, start Start::View;
        /// Whether connected shapes count as one thing.
        neighbours: bool = false, "Keep connected shapes together", Kind::Switch, TOGETHER_HELP,
            start Start::Neighbours;
    }
}

settings! {
    /// Moves things so that they are the same distance apart. The outer two stay.
    pub struct SpaceEvenly {
        /// What has the same distance.
        spacing: Spacing = Spacing::Across, "Same distance between", Spacing::KIND, "";
        /// From where it is seen.
        view: Placement<Decimal> = Placement::IDENTITY, "Seen from", Kind::Frame, VIEW_HELP, start Start::View;
        /// Whether connected shapes count as one thing.
        neighbours: bool = false, "Keep connected shapes together", Kind::Switch, TOGETHER_HELP,
            start Start::Neighbours;
    }
}

settings! {
    /// Moves points to the nearest lines of a grid.
    pub struct SnapToGrid {
        /// How far the lines of the grid are apart.
        size: Decimal = Decimal::ONE, "Grid",
            Kind::Number { least: Decimal::new(1, 6), most: Decimal::new(1_000_000, 0), unit: Unit::Length }, "",
            start Start::Grid;
        /// Which coordinates change.
        axes: Axes = Axes::ALL, "Change", Kind::Axes, "";
        /// Whether shapes with common points follow.
        neighbours: bool = false, "Move neighbours too", Kind::Switch, "Shapes that share a point follow with it.",
            start Start::Neighbours;
    }
}

/// One thing that moves as a whole: where it begins and ends in the direction that counts, and how far it moves there.
#[derive(Clone, Copy)]
struct Thing {
    from: Decimal,
    to: Decimal,
    by: Decimal,
}

impl Thing {
    fn middle(&self) -> Decimal {
        (self.from + self.to) * Decimal::new(5, 1)
    }

    /// The place that counts: its beginning, its middle or its end.
    fn at(&self, place: Edge) -> Decimal {
        match place {
            Edge::From => self.from,
            Edge::Middle => self.middle(),
            Edge::To => self.to,
        }
    }
}

#[derive(Clone, Copy)]
enum Edge {
    From,
    Middle,
    To,
}

/// The selected lines, divided into things.
struct Things {
    /// The number of the thing that each selected line belongs to.
    lines: BTreeMap<LineId, usize>,
    /// The number of the thing that has a point, if connected shapes stay together.
    points: BTreeMap<VertexKey, usize>,
    all: Vec<Thing>,
}

impl Things {
    fn new(input: &Input<'_>, direction: Point, together: bool) -> Self {
        let mut lines: BTreeMap<LineId, usize> = BTreeMap::new();
        let mut points: BTreeMap<VertexKey, usize> = BTreeMap::new();
        let mut all: Vec<Thing> = Vec::new();
        // Things that turned out to be one point to the one that goes on.
        let mut joined: Vec<usize> = Vec::new();
        let last = |joined: &[usize], mut at: usize| {
            while joined[at] != at {
                at = joined[at];
            }
            at
        };
        let flattened = input.flattened();
        let selected = flattened.shapes.iter().filter(|placed| input.selection.lines.contains(&placed.line));
        for placed in selected {
            let mut own = lines.get(&placed.line).map(|at| last(&joined, *at));
            for point in ends(&placed.shape) {
                let place = direction.dot(*point);
                let known = own.unwrap_or_else(|| {
                    joined.push(all.len());
                    all.push(Thing { from: place, to: place, by: Decimal::ZERO });
                    all.len() - 1
                });
                let mut thing = known;
                if together {
                    let other = *points.entry(VertexKey::new(*point)).or_insert(known);
                    thing = last(&joined, other);
                    if thing != known {
                        joined[known] = thing;
                        let (from, to) = (all[known].from.min(all[thing].from), all[known].to.max(all[thing].to));
                        (all[thing].from, all[thing].to) = (from, to);
                    }
                }
                all[thing].from = all[thing].from.min(place);
                all[thing].to = all[thing].to.max(place);
                own = Some(thing);
                lines.insert(placed.line, thing);
            }
        }
        // From here on every line and point knows its thing directly, and the numbers have no gaps.
        let kept: Vec<usize> = (0..all.len()).filter(|at| joined[*at] == *at).collect();
        let number = |at: &mut usize| *at = kept.binary_search(&last(&joined, *at)).unwrap_or_default();
        lines.values_mut().for_each(number);
        points.values_mut().for_each(number);
        Self { lines, points, all: kept.into_iter().map(|at| all[at]).collect() }
    }

    /// Moves every thing as far as it says.
    fn moved(&self, input: &Input<'_>, direction: Point) -> Output {
        let by = |thing: usize| direction * self.all[thing].by;
        let is_still = |thing: &usize| self.all[*thing].by.is_zero();
        let changes = input.document.lines().filter_map(|line| {
            let own = self.lines.get(&line.id());
            match line.meaning() {
                Meaning::Shape(shape) => {
                    let mut shape = (**shape).clone();
                    let mut moves = false;
                    for point in shape.points_mut() {
                        let thing = own.or_else(|| self.points.get(&VertexKey::new(*point)));
                        if let Some(thing) = thing.filter(|thing| !is_still(thing)) {
                            *point = *point + by(*thing);
                            moves = true;
                        }
                    }
                    let change = |shape: ldraw::Shape| Change::Replace(line.id(), shape.to_string());
                    moves.then(|| sound(shape).map_or(Change::Remove(line.id()), change))
                }
                Meaning::Reference(reference) => {
                    let thing = own.filter(|thing| !is_still(thing))?;
                    let offset = reference.placement.offset + by(*thing);
                    let placement = Placement { offset, ..reference.placement };
                    let reference = Reference { placement, ..(**reference).clone() };
                    Some(Change::Replace(line.id(), reference.to_string()))
                }
                _ => None,
            }
        });
        let edit: Edit = changes.collect();
        let count = self.all.iter().filter(|thing| !thing.by.is_zero()).count();
        let counts = vec![Count::new(count, "moved thing", "moved things")];
        Output { edit, select: Select::Same, counts, ..Output::default() }
    }

    /// The numbers of the things, sorted by one of their places.
    fn sorted(&self, by: Edge) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.all.len()).collect();
        order.sort_by_key(|at| self.all[*at].at(by));
        order
    }
}

fn whole(number: usize) -> Decimal {
    Decimal::new(number as i128, 0)
}

impl Operation for Align {
    const ID: &'static str = "align";
    const TITLE: &'static str = "Align";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &[
        "Align Left Edges",
        "Align Horizontal Centers",
        "Align Right Edges",
        "Align Top Edges",
        "Align Vertical Centers",
        "Align Bottom Edges",
    ];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let [right, down, _] = self.view.matrix.columns();
        let (direction, edge) = match self.side {
            Side::Left => (right, Edge::From),
            Side::Centre => (right, Edge::Middle),
            Side::Right => (right, Edge::To),
            Side::Top => (down, Edge::From),
            Side::Middle => (down, Edge::Middle),
            Side::Bottom => (down, Edge::To),
        };
        let mut things = Things::new(input, direction, self.neighbours);
        let places = things.all.iter().map(|thing| thing.at(edge));
        let goal = match edge {
            Edge::From => places.min(),
            Edge::To => places.max(),
            Edge::Middle => {
                let sum = places.fold(Decimal::ZERO, |sum, place| sum + place);
                sum.checked_div(whole(things.all.len()))
            }
        };
        let Some(goal) = goal.filter(|_| things.all.len() > 1) else {
            return Err(Refusal::NeedsSelection("two or more things".into()));
        };
        for thing in &mut things.all {
            thing.by = goal - thing.at(edge);
        }
        Ok(things.moved(input, direction))
    }
}

impl Operation for SpaceEvenly {
    const ID: &'static str = "space-evenly";
    const TITLE: &'static str = "Space evenly";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &[
        "Distribute Left Edges",
        "Distribute Horizontal Centers",
        "Distribute Right Edges",
        "Distribute Horizontally",
        "Distribute Top Edges",
        "Distribute Vertical Centers",
        "Distribute Bottom Edges",
        "Distribute Vertically",
    ];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let [right, down, _] = self.view.matrix.columns();
        let (direction, edge) = match self.spacing {
            Spacing::Left => (right, Some(Edge::From)),
            Spacing::Centre => (right, Some(Edge::Middle)),
            Spacing::Right => (right, Some(Edge::To)),
            Spacing::Across => (right, None),
            Spacing::Top => (down, Some(Edge::From)),
            Spacing::Middle => (down, Some(Edge::Middle)),
            Spacing::Bottom => (down, Some(Edge::To)),
            Spacing::Down => (down, None),
        };
        let mut things = Things::new(input, direction, self.neighbours);
        let order = things.sorted(edge.unwrap_or(Edge::From));
        let ([first, .., last], true) = (&order[..], order.len() > 2) else {
            return Err(Refusal::NeedsSelection("three or more things".into()));
        };
        let steps = whole(order.len() - 1);
        match edge {
            Some(edge) => {
                let start = things.all[*first].at(edge);
                let step = (things.all[*last].at(edge) - start).checked_div(steps).unwrap_or_default();
                for (number, at) in order.iter().enumerate() {
                    let thing = &mut things.all[*at];
                    thing.by = start + step * whole(number) - thing.at(edge);
                }
            }
            None => {
                let start = things.all[*first].from;
                let end = things.all.iter().map(|thing| thing.to).max().unwrap_or_default();
                let filled = things.all.iter().fold(Decimal::ZERO, |sum, thing| sum + (thing.to - thing.from));
                let gap = (end - start - filled).checked_div(steps).unwrap_or_default();
                let mut next = things.all[*first].to + gap;
                for at in &order[1..order.len() - 1] {
                    let thing = &mut things.all[*at];
                    thing.by = next - thing.from;
                    next = thing.to + thing.by + gap;
                }
            }
        }
        Ok(things.moved(input, direction))
    }
}

impl Operation for SnapToGrid {
    const ID: &'static str = "snap-to-grid";
    const TITLE: &'static str = "Snap to grid";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &["Snap To Grid"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let grip = Grip::new(input.document, input.selection, self.neighbours);
        if grip.is_empty() {
            return Err(Refusal::NeedsSelection("what you want to snap".into()));
        }
        let snapped = |point: Point| self.axes.choose(point.map(|value| self.nearest(value)), point);
        let edit = grip.changed(false, snapped, |reference| Placement {
            offset: snapped(reference.placement.offset),
            ..reference.placement
        });
        let points = crate::keyed(input.selection.points.values().map(|point| snapped(*point)));
        let selection = crate::Selection { points, ..input.selection.clone() };
        let counts = vec![Count::new(edit.changes.len(), "snapped line", "snapped lines")];
        Ok(Output { edit, select: Select::These(selection), counts, ..Output::default() })
    }
}

impl SnapToGrid {
    /// The nearest multiple of the grid; from the middle it goes towards 0.
    fn nearest(&self, value: Decimal) -> Decimal {
        let steps = value.abs().checked_div(self.size).unwrap_or_default();
        let rest = steps.checked_rem(Decimal::ONE).unwrap_or_default();
        let up = if rest > Decimal::new(5, 1) { Decimal::ONE } else { Decimal::ZERO };
        let snapped = (steps - rest + up) * self.size;
        if value.is_negative() { -snapped } else { snapped }
    }
}
