/// Two things that are joined, by their numbers: the same in both directions.
pub fn pair(a: usize, b: usize) -> [usize; 2] {
    [a.min(b), a.max(b)]
}

/// Sorts things, by their numbers from 0, into groups: whatever is linked with each other, also through others.
pub fn groups<I: IntoIterator<Item = usize>>(count: usize, linked: impl Fn(usize) -> I) -> Vec<Vec<usize>> {
    let mut is_sorted = vec![false; count];
    let mut groups = Vec::new();
    for first in 0..count {
        let mut group = Vec::new();
        let mut found = vec![first];
        while !found.is_empty() {
            found.retain(|thing| !std::mem::replace(&mut is_sorted[*thing], true));
            group.extend(&found);
            found = found.into_iter().flat_map(&linked).collect();
        }
        if !group.is_empty() {
            groups.push(group);
        }
    }
    groups
}
