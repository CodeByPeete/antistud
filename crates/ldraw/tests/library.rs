//! Reads the whole official library. Needs `oracle/setup`.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use ldraw::{Document, Meaning};

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.reference/library")
}

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "dat") {
            found.push(path);
        }
    }
}

#[test]
#[ignore = "needs the official library"]
fn every_official_file_is_understood_and_comes_back() {
    let mut all = Vec::new();
    files(&library(), &mut all);
    let (mut lines, mut faulty) = (0, Vec::new());
    let start = Instant::now();
    for path in &all {
        let bytes = fs::read(path).unwrap();
        let document = Document::read(&bytes);
        assert!(document.write() == bytes, "{}", path.display());
        lines += document.len();
        faulty.extend(document.lines().filter_map(|line| match line.meaning() {
            Meaning::Faulty(fault) => Some(format!("{fault:?} {}: {}", path.display(), line.text())),
            _ => None,
        }));
    }
    println!("{} files, {lines} lines, {} faulty, {:?}", all.len(), faulty.len(), start.elapsed());
    println!("{}", faulty.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
    assert!(all.len() > 30_000);
}
