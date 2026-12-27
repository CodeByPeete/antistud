//! Tools that improve what is there, against the original program.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Given, compare};

/// A choice that the original knows as a number.
fn choice(of: &[&str], value: &str) -> String {
    of[value.parse::<usize>().unwrap()].to_owned()
}

/// The opposite of a switch.
fn not(value: &str) -> String {
    (value == "false").to_string()
}

fn rectangles(given: &Given) -> Vec<(&'static str, String)> {
    let translate = |(name, value): (&String, &String)| match name.as_str() {
        "maximumAngle" => ("angle", value.clone()),
        "colourise" => ("coloured", value.clone()),
        "noQuadConversation" => ("triangles", not(value)),
        "noBorderedQuadToRectConversation" => ("rectangles", not(value)),
        "noRectConversationOnAdjacentCondlines" => ("beside_conditional", not(value)),
        "noDecimalsInRectPrims" => ("any_matrix", not(value)),
        "scope" => ("scope", choice(&["part", "selection"], value)),
        _ => unreachable!("{name}"),
    };
    given.iter().map(translate).collect()
}

/// proves: GEA-110 GEA-111 GEA-112 GEA-113 GEA-114 GEA-115 GEA-116 GEA-117 GEA-118 GEA-118a GEA-119
#[test]
#[ignore = "needs oracle/setup"]
fn joins_into_rectangles() {
    compare("join-rectangles", "rectifier", 1e-9, rectangles);
}

/// proves: GEB-004 GEA-120
#[test]
#[ignore = "needs oracle/setup"]
fn splits_quads() {
    compare("split-triangles", "splitquads", 1e-9, |_| vec![]);
}

/// proves: GEA-120 GEA-121
#[test]
#[ignore = "needs oracle/setup"]
fn takes_rectangles_apart() {
    compare("split-triangles", "unrectifier", 1e-9, |given| {
        let quads = given.get("split").cloned().unwrap_or_else(|| "true".into());
        vec![("scope", "part".into()), ("primitives", "true".into()), ("quads", quads)]
    });
}

/// proves: GEB-001 GEB-002
#[test]
#[ignore = "needs oracle/setup"]
fn splits_lines() {
    compare("split-lines", "splitlines", 1e-9, |given| {
        given.get("parts").map(|n| ("parts", n.clone())).into_iter().collect()
    });
}

/// Whole samples in which a coloured triangle has several neighbours of its colour are left out: there the original
/// turns one triangle twice, so that surfaces lie over each other. The jobs named `pairs` use parts of them.
///
/// proves: GEB-005
#[test]
#[ignore = "needs oracle/setup"]
fn turns_diagonals() {
    compare("turn-diagonal", "flip", 1e-9, |_| vec![]);
}
