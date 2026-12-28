use std::fmt::Display;

use ldraw::{Author, Document, Kind};

use super::header::header;

/// What came out of an STL file.
#[derive(Clone, Debug)]
pub struct Imported {
    /// The part, with one triangle for each facet. Nothing is scaled or turned.
    pub document: Document,
    /// How many facets there are.
    pub facets: usize,
    /// How many of them can't be read and were left out.
    pub faulty: usize,
}

/// Reads an STL file, as text or as numbers.
pub fn read_stl(bytes: &[u8], name: &str, author: &Author) -> Imported {
    let mut lines = header(author, Kind::Part, name, "STL-Import");
    lines.extend(["0 BFC CERTIFY CCW", ""].map(str::to_owned));
    let before = lines.len();
    let count = bytes.get(80..84).and_then(|count| count.try_into().ok()).map_or(0, u32::from_le_bytes);
    // Some programs also begin files of numbers with "solid". Their length gives them away.
    let start = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes).trim_ascii_start();
    let is_solid = start.get(..5).is_some_and(|word| word.eq_ignore_ascii_case(b"solid"));
    let is_text = is_solid && bytes.len() as u64 != 84 + 50 * u64::from(count);
    let faulty = if is_text { text(&String::from_utf8_lossy(bytes), &mut lines) } else { numbers(bytes, &mut lines) };
    let facets = lines.len() - before;
    lines.push(String::new());
    Imported { document: Document::parse(&lines.join("\r\n")), facets, faulty }
}

fn triangle<T: Display>(numbers: impl IntoIterator<Item = T>) -> String {
    numbers.into_iter().fold(String::from("3 16"), |line, number| format!("{line} {number}"))
}

/// Every `endfacet` closes a facet. Its corners are the lines with `vertex` before it.
fn text(text: &str, lines: &mut Vec<String>) -> usize {
    let mut corners: Vec<&str> = Vec::new();
    let mut faulty = 0;
    for line in text.lines() {
        let mut words = line.split_ascii_whitespace();
        match words.next().map(str::to_ascii_lowercase).as_deref() {
            Some("facet") => corners.clear(),
            Some("vertex") => corners.extend(words),
            Some("endfacet") => {
                let is_number = |word: &&str| word.parse::<f64>().is_ok_and(f64::is_finite);
                if corners.len() == 9 && corners.iter().all(is_number) {
                    lines.push(triangle(corners.drain(..)));
                } else {
                    faulty += 1;
                }
            }
            _ => {}
        }
    }
    faulty
}

/// After 84 bytes, 50 for each facet: its direction, three corners and two bytes without a meaning.
fn numbers(bytes: &[u8], lines: &mut Vec<String>) -> usize {
    let facets = bytes.get(84..).unwrap_or_default().chunks(50);
    let mut faulty = 0;
    for facet in facets {
        let (corners, _) = facet.get(12..48).unwrap_or_default().as_chunks::<4>();
        let corners: Vec<f32> = corners.iter().map(|number| f32::from_le_bytes(*number)).collect();
        if corners.len() == 9 && corners.iter().all(|number| number.is_finite()) {
            lines.push(triangle(corners));
        } else {
            faulty += 1;
        }
    }
    faulty
}
