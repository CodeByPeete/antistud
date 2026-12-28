//! Moving, turning and stretching by exact numbers, against the original program.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

mod common;

use common::{Given, compare};
use decimal::Decimal;

/// Three numbers of a job as a point. Only the axes that take part count.
fn point(given: &Given, names: [&str; 3], usual: &str) -> String {
    let axes = given.get("axes").map_or("XYZ", String::as_str);
    let value = |(name, axis)| given.get(name).filter(|_| names[0] == "px" || axes.contains(axis)).map_or(usual, |v| v);
    names.into_iter().zip(["X", "Y", "Z"]).map(value).collect::<Vec<_>>().join(" ")
}

/// Settings that all of these tools have.
fn common_settings(given: &Given) -> Vec<(&'static str, String)> {
    let switch = |name: &str| given.get(name).cloned().unwrap_or_else(|| "false".into());
    let handle = given.get("handle").filter(|_| given.contains_key("local"));
    // The original's swap happens around the handle, everything else around a pivot of its own.
    let axes = handle.map_or("1 0 0 0 1 0 0 0 1", |handle| handle.splitn(4, ' ').last().unwrap());
    let centre = match handle.filter(|_| given.contains_key("pair")) {
        Some(handle) => handle.splitn(4, ' ').take(3).collect::<Vec<_>>().join(" "),
        None => point(given, ["px", "py", "pz"], "0"),
    };
    vec![("frame", format!("{centre} {axes}")), ("copy", switch("copy")), ("neighbours", switch("adjacent"))]
}

const XYZ: [&str; 3] = ["x", "y", "z"];

fn times(given: &Given) -> String {
    given.get("times").cloned().unwrap_or_else(|| "1".into())
}

/// proves: GEB-049 DLG-091 DLG-091a DLG-094 DLG-095
#[test]
#[ignore = "needs oracle/setup"]
fn moves() {
    compare("move", "translate", 1e-9, |given| {
        [common_settings(given), vec![("by", point(given, XYZ, "0")), ("times", times(given))]].concat()
    });
}

/// proves: GEB-050 DLG-079 DLG-082 DLG-083 DLG-084
#[test]
#[ignore = "needs oracle/setup"]
fn rotates() {
    compare("rotate", "rotate", 1e-9, |given| {
        let axis = given["axes"].to_lowercase();
        let angle = given[&axis].clone();
        [common_settings(given), vec![("axis", axis), ("angle", angle), ("times", times(given))]].concat()
    });
}

/// proves: GEB-051 DLG-087 DLG-088 DLG-089
#[test]
#[ignore = "needs oracle/setup"]
fn scales() {
    compare("scale", "scale", 1e-9, |given| [common_settings(given), vec![("by", point(given, XYZ, "1"))]].concat());
}

/// proves: GEB-047 DLG-097 DLG-102
#[test]
#[ignore = "needs oracle/setup"]
fn sets_coordinates() {
    compare("set-coordinates", "set", 1e-9, |given| {
        [common_settings(given), vec![("to", point(given, XYZ, "0")), ("axes", given["axes"].clone())]].concat()
    });
}

/// proves: GEB-048 DLG-105 DLG-106
#[test]
#[ignore = "needs oracle/setup"]
fn swaps_axes() {
    compare("swap-axes", "swap", 1e-9, |given| {
        [common_settings(given), vec![("axes", given["pair"].to_lowercase())]].concat()
    });
}

/// proves: GEA-170 GEA-171 GEA-172 TXT-107 TXT-108 TXT-109
#[test]
#[ignore = "needs oracle/setup"]
fn rounds() {
    compare("round", "round", f64::from(Decimal::ZERO.to_f32()), |given| {
        let own = given.iter().filter_map(|(name, value)| match name.as_str() {
            "coordinates" => Some(("coordinates", value.clone())),
            "matrices" => Some(("matrices", value.clone())),
            "axes" => Some(("axes", value.clone())),
            "adjacent" => Some(("neighbours", value.clone())),
            _ => None,
        });
        own.collect()
    });
}
