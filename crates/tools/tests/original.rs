//! Lets every tool do the jobs that the original program did, and compares what came out.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use ldraw::{Document, Library, Place};
use oracle::Job;
use tools::{Input, Selection, Setup, TOOLS};

/// Runs our tool on the part of a job.
fn ours(tool: &str, job: &Job, library: &mut Library, setup: &Setup) -> Document {
    let document = job.part();
    oracle::add_neighbours(library, job);
    oracle::load(library, &document);
    let palette = oracle::palette();
    let selection = Selection::default();
    let input = Input {
        document: &document,
        file: None,
        library,
        palette: &palette,
        selection: &selection,
        place: Place::End,
        progress: &|_| {},
    };
    let tool = TOOLS.iter().find(|known| known.id == tool).unwrap();
    let output = tool.run(&input, setup).unwrap();
    document.apply(&output.edit).unwrap().document
}

/// Fails if a tool doesn't make the same lines as the original in one of its jobs. `translate` gives the name and
/// value of a setting in our words.
fn compare(tool: &str, original: &str, tolerance: f64, translate: impl Fn(&str, &str) -> (&'static str, String)) {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs(original) {
        let settings = job.settings.iter().map(|(name, value)| translate(name, value));
        let setup = settings.map(|(name, value)| (name.to_owned(), value)).collect();
        let document = ours(tool, &job, &mut library, &setup);
        let differences = job.differences(&document.text(), tolerance);
        if !differences.is_empty() {
            let first: Vec<_> = differences.iter().take(6).map(String::as_str).collect();
            failed.push(format!("{}: {} differences\n  {}", job.name, differences.len(), first.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// proves: GEA-100 GEA-102 GEA-104 GEA-105 GEA-106 GEA-107 GEA-108
#[test]
#[ignore = "needs oracle/setup"]
fn add_edges() {
    compare("add-edges", "edger2", 1e-9, |name, value| match name {
        "equalDistance" => ("precision", value.into()),
        "af" => ("flat", value.into()),
        "ac" => ("round", value.into()),
        "ae" => ("sharp", value.into()),
        "condlineOnQuads" => ("bent", value.into()),
        "scope" => ("scope", ["everything", "own"][value.parse::<usize>().unwrap()].into()),
        "unmatchedMode" => ("open", ["include", "exclude", "only"][value.parse::<usize>().unwrap()].into()),
        _ => unreachable!("{name}"),
    });
}
