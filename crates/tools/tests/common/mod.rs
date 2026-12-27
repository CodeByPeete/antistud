//! What all proofs of tools share: they do the jobs that the original program did and compare what came out.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

use ldraw::{Document, Drawn, Library, Line, Place, flatten};
use oracle::Job;
use tools::{Fonts, Input, Output, Refusal, Select, Selection, Setup, Tool, keyed};

/// The settings of a job, by their names in the original.
pub type Given = BTreeMap<String, String>;

/// What was selected in a job, for us.
pub fn selection(job: &Job, document: &Document) -> Selection {
    let is_selected = |(at, line): &(usize, &Arc<Line>)| {
        Drawn::of(line.meaning()).is_some() && job.lines.as_ref().is_none_or(|numbers| numbers.contains(&(at + 1)))
    };
    let lines = document.lines().enumerate().filter(is_selected).map(|(_, line)| line.id()).collect();
    Selection { lines, points: keyed(job.points.iter().copied()), ..Selection::default() }
}

/// Runs a tool on a part of a job.
pub fn run(tool: &str, job: &Job, library: &mut Library, setup: &Setup) -> (Document, Result<Output, Refusal>) {
    let document = job.part();
    oracle::add_neighbours(library, job);
    oracle::load(library, &document);
    let palette = oracle::palette();
    let selection = selection(job, &document);
    let input = Input {
        document: &document,
        file: None,
        library,
        palette: &palette,
        selection: &selection,
        place: Place::End,
        fonts: &Fonts::default(),
        progress: &|_| {},
    };
    let output = Tool::named(tool).unwrap().run(&input, setup);
    (document, output)
}

/// What we made of a job, written like the original's result. A tool that refuses leaves the part as it is.
fn ours(tool: &str, job: &Job, library: &mut Library, setup: &Setup) -> String {
    let (before, output) = run(tool, job, library, setup);
    let output = match output {
        Ok(output) => output,
        Err(Refusal::Setting(wrong)) => panic!("{}: {wrong}", job.name),
        Err(_) => Output::default(),
    };
    let applied = before.apply(&output.edit).unwrap();
    if !job.shows_selection {
        return applied.document.text();
    }
    let selection = match output.select {
        Select::Same => selection(job, &before),
        Select::Added => Selection { lines: applied.inserted.into_iter().collect(), ..Selection::default() },
        Select::These(selection) => selection,
    };
    report(&selection, &applied.document, library)
}

/// A selection as `oracle/java/Oracle.java` writes it.
fn report(selection: &Selection, document: &Document, library: &Library) -> String {
    let mut text = String::new();
    for number in selection.lines.iter().filter_map(|line| document.position(*line)) {
        writeln!(text, "line {}", number + 1).unwrap();
    }
    if !selection.inside.is_empty() {
        for placed in flatten(document, None, library).shapes {
            if placed.inside.is_some_and(|at| selection.inside.contains(&(placed.line, at))) {
                writeln!(text, "inside {}", placed.shape).unwrap();
            }
        }
    }
    for point in selection.points.values() {
        let [x, y, z] = point.0.map(|value| value.stripped().to_string());
        writeln!(text, "point {x} {y} {z}").unwrap();
    }
    text
}

/// Fails if a tool doesn't make the same lines as the original in one of its jobs. `translate` gives the settings of a
/// job in our words.
pub fn compare(tool: &str, original: &str, tolerance: f64, translate: impl Fn(&Given) -> Vec<(&'static str, String)>) {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    let jobs = oracle::jobs(original);
    assert!(!jobs.is_empty(), "there are no jobs for {original}");
    for job in jobs {
        let setup = translate(&job.settings).into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        let differences = job.differences(&ours(tool, &job, &mut library, &setup), tolerance);
        if !differences.is_empty() {
            let first: Vec<_> = differences.iter().take(6).map(String::as_str).collect();
            failed.push(format!("{}: {} differences\n  {}", job.name, differences.len(), first.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
