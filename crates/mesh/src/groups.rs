/// Sorts things, by their numbers from 0, into groups: whatever is linked with each other, also through others.
pub(crate) fn groups<I: IntoIterator<Item = usize>>(count: usize, linked: impl Fn(usize) -> I) -> Vec<Vec<usize>> {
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
