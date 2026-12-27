use decimal::Decimal;

/// How much larger than wanted a stack of primitives may get.
const DEVIATION: f64 = 0.001;
/// How exact radii and deviations are.
const STEP: f64 = 1e-8;
/// The smallest scale of a primitive.
const LEAST_SCALE: f64 = 0.1;
/// The most primitives in a stack.
const MOST: usize = 46;
/// How many groups of sizes of the same length are kept at most, and how many of them are looked at in one search. Both
/// only matter for kinds of libraries that don't exist, and keep the search short there too.
const GROUPS: usize = 200_000;
const VISITS: usize = 30_000_000;
/// Finding out whether one stack is possible takes as long as looking at so many groups.
const WEIGHT: usize = 50;

/// Primitives inside each other, whose radii follow without a gap.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// The size and the scale of every primitive, from the inside to the outside. Each one goes from its scale times
    /// its size to its scale times one more than its size.
    pub pieces: Vec<(u32, f64)>,
    /// How much larger than wanted the last radius is.
    pub deviation: f64,
}

/// The stack from one radius to a larger one with the fewest primitives of these sizes, of those the one with the
/// smallest deviation, and of those the one with the shortest numbers.
///
/// A primitive of size `r` makes the radius `1 + 1/r` times larger, wherever it is in the stack. So only the sum of the
/// logarithms counts, and the scales are largest when the sizes go up. That makes a search in the middle possible: two
/// sorted lists of all halves are gone through against each other.
pub fn stack(sizes: &[u32], from: f64, to: f64) -> Option<Stack> {
    let mut growths: Vec<Piece> = sizes.iter().map(|size| Piece { size: *size, growth: growth(*size) }).collect();
    // Larger ones could only be used where the radius is already too large.
    growths.retain(|piece| f64::from(piece.size) * LEAST_SCALE <= to + DEVIATION);
    growths.sort_by_key(|piece| piece.size);
    if f64::from(growths.first()?.size) * LEAST_SCALE > from + STEP {
        return None;
    }
    let (most, least) = (growths.first()?.growth, growths.last()?.growth);
    let mut search = Search { pieces: growths, groups: vec![vec![Group::default()]], from, to, visits: 0, best: None };
    for count in 1..=MOST {
        if count as f64 * least > (search.reach() / from).ln() {
            break;
        }
        if count as f64 * most >= ((to - STEP) / from).ln() {
            search.extend(count.div_ceil(2));
            search.start(&mut Vec::new(), count);
        }
        if search.best.is_some() || search.visits > VISITS {
            break;
        }
    }
    let (_, stack) = search.best?;
    Some(stack)
}

/// The logarithm of how many times larger a primitive makes the radius.
fn growth(size: u32) -> f64 {
    f64::from(size).recip().ln_1p()
}

#[derive(Clone, Copy)]
struct Piece {
    size: u32,
    growth: f64,
}

/// Some sizes that go up, with the sum of their growths.
#[derive(Clone, Copy, Default)]
struct Group {
    growth: f64,
    /// Positions in the list of sizes, one more than there, so that 0 is none.
    pieces: [u8; MOST / 2 + 1],
}

struct Search {
    pieces: Vec<Piece>,
    /// All groups with no, one, two… sizes, the one that grows least first.
    groups: Vec<Vec<Group>>,
    from: f64,
    to: f64,
    visits: usize,
    /// The deviation in steps and the length of the numbers, which have to be as small as possible, with the stack.
    best: Option<((u64, usize), Stack)>,
}

impl Search {
    /// The largest radius that isn't worse than what was found.
    fn reach(&self) -> f64 {
        self.to + self.best.as_ref().map_or(DEVIATION, |((steps, _), _)| *steps as f64 * STEP) + STEP / 2.0
    }

    /// Makes the lists of groups up to so many sizes, as long as they don't get too long.
    fn extend(&mut self, longest: usize) {
        while let Some(last) = self.groups.last()
            && self.groups.len() <= longest
        {
            let length = self.groups.len() - 1;
            let mut next = Vec::new();
            for group in last {
                let first = length.checked_sub(1).map_or(0, |at| usize::from(group.pieces[at]) - 1);
                for (at, piece) in self.pieces.iter().enumerate().skip(first) {
                    let mut group = *group;
                    group.growth += piece.growth;
                    group.pieces[length] = at as u8 + 1;
                    next.push(group);
                }
                if next.len() > GROUPS {
                    return;
                }
            }
            next.sort_by(|a, b| a.growth.total_cmp(&b.growth));
            self.groups.push(next);
        }
    }

    /// Tries all stacks that begin with these sizes and have so many more. The beginning gets longer until two groups
    /// can be the rest.
    fn start(&mut self, start: &mut Vec<u32>, more: usize) {
        let radius = start.iter().fold(self.from, |radius, size| radius * growth(*size).exp());
        if more.div_ceil(2) < self.groups.len() {
            return self.meet(start, radius, more);
        }
        let first = start.last().copied().unwrap_or(0);
        for at in self.pieces.partition_point(|piece| piece.size < first)..self.pieces.len() {
            let piece = self.pieces[at];
            // The other ones aren't smaller, so none of them makes it grow more than this one.
            let is_far = radius * (more as f64 * piece.growth).exp() < self.to - STEP;
            if is_far || radius / f64::from(piece.size) < LEAST_SCALE - STEP || self.visits > VISITS {
                break;
            }
            let least = self.pieces.last().map_or(0.0, |piece| piece.growth) * (more - 1) as f64;
            if radius * (piece.growth + least).exp() <= self.reach() {
                start.push(piece.size);
                self.start(start, more - 1);
                start.pop();
            }
        }
    }

    /// Tries all pairs of groups that have so many sizes together and get to the wanted radius.
    fn meet(&mut self, start: &[u32], radius: f64, more: usize) {
        let groups = std::mem::take(&mut self.groups);
        let (small, large) = (&groups[more / 2], &groups[more - more / 2]);
        let wanted = ((self.to - STEP / 2.0) / radius).ln();
        let mut end = (self.reach() / radius).ln();
        let mut from = large.len();
        for group in small {
            while from > 0 && large[from - 1].growth + group.growth >= wanted {
                from -= 1;
                self.visits += 1;
            }
            for other in &large[from..] {
                if group.growth + other.growth > end || self.visits > VISITS {
                    break;
                }
                self.visits += WEIGHT;
                if self.weigh(start, group, other) {
                    end = (self.reach() / radius).ln();
                }
            }
            if self.visits > VISITS {
                break;
            }
        }
        self.groups = groups;
    }

    /// Keeps a stack if it is possible and better than the best one.
    fn weigh(&mut self, start: &[u32], group: &Group, other: &Group) -> bool {
        let found = [group, other].into_iter().flat_map(|group| group.pieces).filter(|at| *at > 0);
        let mut sizes: Vec<u32> = start.to_vec();
        sizes.extend(found.map(|at| self.pieces[usize::from(at) - 1].size));
        sizes.sort_unstable();
        let mut radius = self.from;
        let pieces = sizes.iter().map(|size| {
            let scale = radius / f64::from(*size);
            radius += scale;
            (*size, scale)
        });
        let pieces: Vec<_> = pieces.collect();
        let deviation = (radius - self.to).max(0.0);
        if pieces.iter().any(|(_, scale)| *scale < LEAST_SCALE - STEP) || deviation > DEVIATION + STEP {
            return false;
        }
        let length = |scale: f64| Decimal::from_f64(scale).round_places(8).stripped().to_string().len();
        let rank = ((deviation / STEP).round() as u64, pieces.iter().map(|(_, scale)| length(*scale)).sum());
        let is_better = self.best.as_ref().is_none_or(|(best, _)| rank < *best);
        if is_better {
            self.best = Some((rank, Stack { pieces, deviation }));
        }
        is_better
    }
}
