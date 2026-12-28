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
pub struct Stack {
    /// The size and the scale of every primitive, from the inside to the outside. Each one goes from its scale times
    /// its size to its scale times one more than its size.
    pub pieces: Vec<(u32, f64)>,
    /// How much larger than wanted the last radius is.
    pub deviation: f64,
}

/// The stack from one radius to a larger one with the fewest primitives of these sizes, which go up. Of those it is the
/// one with the smallest deviation, and of those the one with the shortest numbers.
///
/// A primitive of size `r` makes the radius `1 + 1/r` times larger, wherever it is in the stack. So only the sum of the
/// logarithms counts, and the scales are largest when the sizes go up. That makes a search in the middle possible: two
/// sorted lists of all halves are gone through against each other.
pub fn stack(sizes: &[u32], from: f64, to: f64) -> Option<Stack> {
    // Larger ones could only be used where the radius is already too large.
    let sizes = &sizes[..sizes.partition_point(|size| f64::from(*size) * LEAST_SCALE <= to + DEVIATION)];
    let (smallest, largest) = (*sizes.first()?, *sizes.last()?);
    if f64::from(smallest) * LEAST_SCALE > from + STEP {
        return None;
    }
    let mut search = Search { sizes, from, to, visits: 0, best: None };
    let mut groups = vec![vec![Group::default()]];
    for count in 1..=MOST {
        if count as f64 * growth(largest) > (search.reach() / from).ln() || search.visits > VISITS {
            break;
        }
        if count as f64 * growth(smallest) >= ((to - STEP) / from).ln() {
            extend(&mut groups, sizes, count.div_ceil(2));
            search.start(&groups, &mut Vec::new(), from, count);
        }
        if search.best.is_some() {
            break;
        }
    }
    search.best.map(|(_, stack)| stack)
}

/// The logarithm of how many times larger a primitive makes the radius.
fn growth(size: u32) -> f64 {
    f64::from(size).recip().ln_1p()
}

/// Some sizes that go up, with the sum of their growths.
#[derive(Default)]
struct Group {
    growth: f64,
    sizes: Vec<u32>,
}

/// Makes the lists of all groups with no, one, two… sizes, up to so many and as long as they don't get too long. In
/// each one the group that grows least is the first.
fn extend(groups: &mut Vec<Vec<Group>>, sizes: &[u32], longest: usize) {
    while let Some(last) = groups.last()
        && groups.len() <= longest
    {
        let mut next = Vec::new();
        for group in last {
            let largest = group.sizes.last().copied().unwrap_or(0);
            next.extend(sizes.iter().filter(|size| **size >= largest).map(|size| Group {
                growth: group.growth + growth(*size),
                sizes: [&group.sizes[..], &[*size]].concat(),
            }));
            if next.len() > GROUPS {
                return;
            }
        }
        next.sort_by(|a, b| a.growth.total_cmp(&b.growth));
        groups.push(next);
    }
}

struct Search<'a> {
    sizes: &'a [u32],
    from: f64,
    to: f64,
    visits: usize,
    /// The deviation in steps and the length of the numbers, which have to be as small as possible, with the stack.
    best: Option<((u64, usize), Stack)>,
}

impl Search<'_> {
    /// The largest radius that isn't worse than what was found.
    fn reach(&self) -> f64 {
        self.to + self.best.as_ref().map_or(DEVIATION, |((steps, _), _)| *steps as f64 * STEP) + STEP / 2.0
    }

    /// Tries all stacks that begin with these sizes, which lead to a radius, and have so many more. The beginning gets
    /// longer until two groups can be the rest.
    fn start(&mut self, groups: &[Vec<Group>], start: &mut Vec<u32>, radius: f64, more: usize) {
        if more.div_ceil(2) < groups.len() {
            return self.meet([&groups[more / 2], &groups[more.div_ceil(2)]], start, radius);
        }
        let (sizes, first) = (self.sizes, start.last().copied().unwrap_or(0));
        for size in sizes.iter().copied().filter(|size| *size >= first) {
            // The other ones aren't smaller, so none of them makes it grow more than this one.
            let is_far = radius * (more as f64 * growth(size)).exp() < self.to - STEP;
            if is_far || radius / f64::from(size) < LEAST_SCALE - STEP || self.visits > VISITS {
                break;
            }
            let least = sizes.last().map_or(0.0, |size| growth(*size)) * (more - 1) as f64;
            if radius * (growth(size) + least).exp() <= self.reach() {
                start.push(size);
                self.start(groups, start, radius * growth(size).exp(), more - 1);
                start.pop();
            }
        }
    }

    /// Tries all pairs of groups that get from this radius to the wanted one.
    fn meet(&mut self, [small, large]: [&[Group]; 2], start: &[u32], radius: f64) {
        let wanted = ((self.to - STEP / 2.0) / radius).ln();
        let mut from = large.len();
        for group in small {
            while from > 0 && large[from - 1].growth + group.growth >= wanted {
                from -= 1;
                self.visits += 1;
            }
            for other in &large[from..] {
                if self.visits > VISITS {
                    return;
                }
                if group.growth + other.growth > (self.reach() / radius).ln() {
                    break;
                }
                self.visits += WEIGHT;
                self.weigh([start, &group.sizes, &other.sizes].concat());
            }
        }
    }

    /// Keeps the stack of these sizes if it is possible and better than the best one.
    fn weigh(&mut self, mut sizes: Vec<u32>) {
        sizes.sort_unstable();
        let mut radius = self.from;
        let pieces = sizes.into_iter().map(|size| {
            let scale = radius / f64::from(size);
            radius += scale;
            (size, scale)
        });
        let pieces: Vec<_> = pieces.collect();
        let deviation = (radius - self.to).max(0.0);
        if pieces.iter().any(|(_, scale)| *scale < LEAST_SCALE - STEP) || deviation > DEVIATION + STEP {
            return;
        }
        let length = |scale: f64| Decimal::from_f64(scale).round_places(8).stripped().to_string().len();
        let rank = ((deviation / STEP).round() as u64, pieces.iter().map(|(_, scale)| length(*scale)).sum());
        if self.best.as_ref().is_none_or(|(best, _)| rank < *best) {
            self.best = Some((rank, Stack { pieces, deviation }));
        }
    }
}
