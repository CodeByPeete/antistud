//! Whether surfaces have more in common than corners.

use mesh::Vector;
use mesh::crossing::meets;

const FACE: [[f64; 3]; 4] = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]];

fn meets_face<const N: usize>(other: [[f64; 3]; N]) -> bool {
    let (face, other) = (FACE.map(Vector), other.map(Vector));
    let answer = meets(&face, &other);
    assert_eq!(answer, meets(&other, &face), "the order doesn't matter");
    answer
}

#[test]
fn surfaces_that_cross_lie_on_each_other_or_touch() {
    assert!(meets_face([[2.0, 5.0, -3.0], [8.0, 5.0, -3.0], [5.0, 5.0, 3.0]]), "through its middle");
    assert!(meets_face([[2.0, 2.0, 0.0], [4.0, 2.0, 0.0], [3.0, 4.0, 0.0]]), "inside of it");
    assert!(meets_face([[-5.0, 5.0, 0.0], [15.0, 4.0, 0.0], [15.0, 6.0, 0.0]]), "all across");
    assert!(meets_face([[5.0, 0.0, 0.0], [5.0, -5.0, 0.0], [8.0, -5.0, 0.0]]), "a corner on a side");
    assert!(meets_face([[5.0, -5.0, 0.0], [15.0, 5.0, 0.0], [15.0, -5.0, 0.0]]), "a corner of it on a side");
}

#[test]
fn a_shared_corner_is_nothing_in_common() {
    assert!(!meets_face([[0.0, 0.0, 0.0], [-5.0, 0.0, 0.0], [0.0, -5.0, 0.0]]), "in one plane");
    assert!(!meets_face([[10.0, 10.0, 0.0], [15.0, 12.0, 7.0], [12.0, 15.0, -7.0]]), "in different planes");
    assert!(!meets_face([[10.0005, 10.0, 0.0], [15.0, 12.0, 0.0], [12.0, 15.0, 0.0]]), "rounded differently");
    assert!(!meets_face([[2.0, 2.0, 0.1], [8.0, 2.0, 0.1], [5.0, 8.0, 0.1]]), "above it");
    // All its sides run along sides of the other one.
    assert!(!meets_face([[-0.3, 0.1, 0.2], [-0.3, 7.7, 0.2], [-0.3, 7.7, 4.1], [-0.3, 0.1, 4.1]]), "beside it");
}
