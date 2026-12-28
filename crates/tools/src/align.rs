use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Line, LineId, Meaning, Point, Reference, Shape};
use mesh::{Placement, VertexKey, groups};

use crate::settings::{Axes, Kind, Start, Unit, choice, settings};
use crate::sound::sound;
use crate::tool::{Input, Operation, Output, Refusal, Select};

const VIEW_HELP: &str = "Left, right, top and bottom are meant as seen from here.";
const TOGETHER_HELP: &str = "Selected shapes that share a point move as one, and others that share a point follow.";

choice! {
    /// The side of things that is lined up.
    pub enum Side {
        Left = "left", "Left edges";
        Centre = "centre", "Centres, left to right";
        Right = "right", "Right edges";
        Top = "top", "Top edges";
        Middle = "middle", "Middles, top to bottom";
        Bottom = "bottom", "Bottom edges";
    }
}

choice! {
    /// What gets the same distance.
    pub enum Spacing {
        Left = "left", "Left edges";
        Centre = "centre", "Centres, left to right";
        Right = "right", "Right edges";
        Across = "across", "Gaps, left to right";
        Top = "top", "Top edges";
        Middle = "middle", "Middles, top to bottom";
        Bottom = "bottom", "Bottom edges";
        Down = "down", "Gaps, top to bottom";
    }
}

settings! {
    /// Moves things so that one side of them is on one line.
    pub struct Align {
        side: Side = Side::Left, "Line up", Side::KIND, "";
        view: Placement<Decimal> = Placement::IDENTITY, "Seen from", Kind::Frame, VIEW_HELP, start Start::View;
        neighbours: bool = false, "Keep connected shapes together", Kind::Switch, TOGETHER_HELP,
            start Start::Neighbours;
    }
}

settings! {
    /// Moves things so that they are the same distance apart. The outer two stay.
    pub struct SpaceEvenly {
        spacing: Spacing = Spacing::Across, "Same distance between", Spacing::KIND, "";
        view: Placement<Decimal> = Placement::IDENTITY, "Seen from", Kind::Frame, VIEW_HELP, start Start::View;
        neighbours: bool = false, "Keep connected shapes together", Kind::Switch, TOGETHER_HELP,
            start Start::Neighbours;
    }
}

settings! {
    /// Moves points to the nearest lines of a grid.
    pub struct SnapToGrid {
        size: Decimal = Decimal::ONE, "Grid",
            Kind::Number { least: Decimal::new(1, 6), most: Decimal::new(1_000_000, 0), unit: Unit::Length }, "",
            start Start::Grid;
        axes: Axes = Axes::ALL, "Change", Kind::Axes, "";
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
        let mut files: HashMap<LineId, Vec<Point>> = HashMap::new();
        for placed in input.flattened().shapes.iter().filter(|placed| placed.inside.is_some()) {
            files.entry(placed.line).or_default().extend(placed.shape.ends());
        }
        let lines = input.document.lines().filter(|line| input.selection.lines.contains(&line.id()));
        let points = |line: &Arc<Line>| match line.meaning().shape() {
            Some(shape) => Some((line.id(), shape.ends().to_vec())),
            None => files.remove_entry(&line.id()),
        };
        let lines: Vec<_> = lines.filter_map(points).collect();
        let ends = |at: &usize| &lines[*at].1;
        let mut users: BTreeMap<VertexKey, BTreeSet<usize>> = BTreeMap::new();
        for at in (0..lines.len()).filter(|_| together) {
            ends(&at).iter().for_each(|point| _ = users.entry(VertexKey::new(*point)).or_default().insert(at));
        }
        let beside = |at: usize| {
            let users = ends(&at).iter().filter_map(|point| users.get(&VertexKey::new(*point)));
            users.flatten().copied().collect::<Vec<_>>()
        };
        let mut things = Self { lines: BTreeMap::new(), points: BTreeMap::new(), all: Vec::new() };
        for (number, group) in groups(lines.len(), beside).into_iter().enumerate() {
            let places = || group.iter().flat_map(ends).map(|point| direction.dot(*point));
            let (from, to) = (places().min().unwrap_or_default(), places().max().unwrap_or_default());
            things.all.push(Thing { from, to, by: Decimal::ZERO });
            things.lines.extend(group.iter().map(|at| (lines[*at].0, number)));
            let points = group.iter().flat_map(ends).filter(|_| together);
            things.points.extend(points.map(|point| (VertexKey::new(*point), number)));
        }
        things
    }

    /// Moves every thing as far as it says.
    fn moved(&self, input: &Input<'_>, direction: Point) -> Output {
        let by = |thing: usize| direction * self.all[thing].by;
        let changes = input.document.lines().filter_map(|line| {
            let own = self.lines.get(&line.id());
            match (line.meaning().shape(), line.meaning()) {
                (Some(shape), _) => {
                    let new = (**shape).clone().map(|point| {
                        let thing = own.or_else(|| self.points.get(&VertexKey::new(point)));
                        thing.map_or(point, |thing| point + by(*thing))
                    });
                    let change = |shape: Shape| Change::Replace(line.id(), line.with_drawn(shape));
                    (new != **shape).then(|| sound(new).map_or(Change::Remove(line.id()), change))
                }
                (None, Meaning::Reference(reference)) => {
                    let offset = reference.placement.offset + by(*own?);
                    let placement = Placement { offset, ..reference.placement };
                    let new = Reference { placement, ..(**reference).clone() };
                    (new != **reference).then(|| Change::Replace(line.id(), new.to_string()))
                }
                _ => None,
            }
        });
        let count = self.all.iter().filter(|thing| !thing.by.is_zero()).count();
        Output::new(changes.collect(), Select::Same).count(count, "moved thing", "moved things")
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
        let goal = goal.filter(|_| things.all.len() > 1);
        let goal = goal.ok_or(Refusal::NeedsSelection("two or more things".into()))?;
        for thing in &mut things.all {
            thing.by = goal - thing.at(edge);
        }
        Ok(things.moved(input, direction))
    }
}

impl Operation for SpaceEvenly {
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
                let end = things.all[*last].to;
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
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut grip = input.grip(self.neighbours, Tidy::Usual);
        Refusal::unless_selected(!grip.is_empty(), "what you want to snap")?;
        let snapped = |point: Point| self.axes.choose(point.map(|value| self.nearest(value)), point);
        let edit = grip
            .changed(false, snapped, |whole| Placement { offset: snapped(whole.placement.offset), ..whole.placement });
        let points = crate::keyed(input.selection.points.values().map(|point| snapped(*point)));
        let selection = crate::Selection { points, ..input.selection.clone() };
        let changed = Output::changing(input, edit, "snapped line", "snapped lines");
        Ok(Output { select: Select::These(selection), ..changed })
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
