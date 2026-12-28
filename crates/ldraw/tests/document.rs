//! Reading, changing and writing part files.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use ldraw::{Change, Colour, Document, Edit, Fault, Meaning, Place, ShapeKind};

fn meaning(line: &str) -> Meaning {
    Document::parse(line).line_at(0).unwrap().meaning().clone()
}

fn constants_of(text: &str, at: usize) -> String {
    match Document::parse(text).line_at(at).unwrap().meaning() {
        Meaning::Shape(shape) => shape.to_string(),
        other => format!("{other:?}"),
    }
}

#[test]
fn files_come_back_byte_for_byte() {
    let files: [&[u8]; 8] = [
        b"",
        b"\n",
        b"0 Title\r\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\r\n",
        b"0 Mixed\n0 endings\r\n0 here\r\r\n0 end",
        b"\xEF\xBB\xBF0 Marked\r\n",
        b"0 Old \xE9 encoding\r\n",
        b"  \t2   24 1.000 0 0   +2 0 0  \n\n\n",
        "0 Ünïcode \u{2028} 部品".as_bytes(),
    ];
    for file in files {
        assert_eq!(Document::read(file).write(), file, "{:?}", String::from_utf8_lossy(file));
    }
}

#[test]
fn lines_say_what_they_mean() {
    assert!(matches!(meaning("  "), Meaning::Blank));
    assert!(matches!(meaning("0 3 4 5"), Meaning::Comment));
    assert!(matches!(meaning("6 1"), Meaning::Faulty(Fault::UnknownType(6))));
    assert!(matches!(meaning("12 1"), Meaning::Faulty(Fault::NoType)));
    assert!(matches!(meaning("2 24 0 0 0 1 0"), Meaning::Faulty(Fault::WordCount { found: 7, needed: 8 })));
    assert!(matches!(meaning("2 24 0 0 0 1 0 x"), Meaning::Faulty(Fault::Number)));
    assert!(matches!(meaning("2 red 0 0 0 1 0 0"), Meaning::Faulty(Fault::Colour)));
    assert!(matches!(meaning("2 24 0 0 0 .00001 0 0"), Meaning::Faulty(Fault::SameEnds)));
    assert!(matches!(meaning("1 16 0 0 0 1 0 0 0 0 0 0 0 1 a.dat"), Meaning::Faulty(Fault::Flattened)));
    assert!(matches!(meaning("1 16 0 0 0 1 0 0 0 1 0 0 0 1 s/a.dat"), Meaning::Faulty(Fault::Slash)));
    let Meaning::Reference(reference) = meaning("1 0x2ff8000 1 2 3 1 0 0 0 1 0 0 0 1 my  part.dat") else {
        panic!("not a reference")
    };
    assert_eq!(reference.name, "my part.dat");
    assert_eq!(reference.colour, Colour::Direct([0xff, 0x80, 0]));
}

#[test]
fn shapes_are_written_as_short_as_possible() {
    let Meaning::Shape(shape) = meaning("4 016 0.50 -0.5 1e2 0 0 0 1.10 0 0 3 -0 0") else { panic!("not a shape") };
    assert_eq!(shape.kind(), ShapeKind::Quad);
    assert_eq!(shape.to_string(), "4 16 .5 -.5 100 0 0 0 1.1 0 0 3 0 0");
}

#[test]
fn solids_and_textures_read_and_write() {
    for line in [
        "0 !LPE CSG_CUBOID a 16 1 2 3 1 0 0 0 1 0 0 0 1",
        "0 !LPE CSG_TRANSFORM a b 4 1 2 3 1 .5 0 0 1 0 0 0 1",
        "0 !LPE CSG_UNION a b c",
        "0 !LPE CSG_COMPILE c",
        "0 !LPE CSG_QUALITY 48",
        "0 !LPE CSG_EXT_CFG seg_len= 100000 no_of_tr= 1 curve= 10 center= .5 rot= 0 comp= false invert= false",
    ] {
        let Meaning::Solid(solid) = meaning(line) else { panic!("{line}") };
        assert_eq!(solid.to_string(), line);
    }
    let texture = meaning("0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 \"my picture.png\" GLOSSMAP shine.png");
    let Meaning::Texture(texture) = texture else { panic!("not a texture") };
    let ldraw::TextureLine::Start(projection) = *texture else { panic!("not a start") };
    assert_eq!((projection.picture.as_str(), projection.gloss.as_deref()), ("my picture.png", Some("shine.png")));
    assert!(matches!(meaning("0 !TEXMAP START PLANAR 0 0"), Meaning::Faulty(Fault::Texture)));
}

#[test]
fn edits_keep_the_names_of_other_lines() {
    let before = Document::parse("0 a\n0 b\n0 c\n");
    let ids: Vec<_> = before.lines().map(|line| line.id()).collect();
    let edit = Edit::from_iter([
        Change::Replace(ids[0], "0 A".into()),
        Change::Remove(ids[1]),
        Change::Insert(Place::After(ids[1]), vec!["0 x".into(), "0 y".into()]),
        Change::Insert(Place::End, vec!["0 end".into()]),
    ]);
    let after = before.apply(&edit).unwrap();
    assert_eq!(after.document.text(), "0 A\n0 x\n0 y\n0 c\n0 end\n");
    assert_eq!(after.document.position(ids[2]), Some(3));
    assert_eq!(after.inserted.len(), 3);
    assert_eq!(before.text(), "0 a\n0 b\n0 c\n");

    let difference = after.document.difference(&before);
    assert_eq!(difference.removed, [ids[1]]);
    assert_eq!(difference.changed.len(), 4);
    assert!(!difference.same_positions);
    assert!(after.document.apply(&edit).is_err(), "the line to remove is gone");
}

#[test]
fn a_document_never_runs_out_of_lines() {
    let document = Document::parse("0 a");
    let edit = Edit::from_iter([Change::Remove(document.line_at(0).unwrap().id())]);
    assert_eq!(document.apply(&edit).unwrap().document.text(), "");
}

#[test]
fn constants_reach_the_lines_behind_them() {
    let text =
        "2 24 w 0 0 0 0 0\n0 !LPE CONST w = 1.0/4\n2 24 w 0 0 -w 0 0\n0 !LPE CONST red = 0x2FF0000\n2 red 0 0 0 1 0 0";
    assert_eq!(constants_of(text, 0), "Faulty(Number)");
    assert_eq!(constants_of(text, 2), "2 24 .25 0 0 -.25 0 0");
    assert_eq!(constants_of(text, 4), "2 0x2FF0000 0 0 0 1 0 0");

    let document = Document::parse(text);
    let definition = document.line_at(1).unwrap().id();
    let edit = Edit::from_iter([Change::Replace(definition, "0 !LPE CONST w = 2".into())]);
    let Meaning::Shape(line) = document.apply(&edit).unwrap().document.line_at(2).unwrap().meaning().clone() else {
        panic!("not a line")
    };
    assert_eq!(line.to_string(), "2 24 2 0 0 -2 0 0");
}

#[test]
fn any_text_is_accepted() {
    // A fixed series of odd lines made of pieces that mean something.
    let pieces = [
        "0",
        "1",
        "2",
        "4",
        "5",
        "!LPE",
        "!TEXMAP",
        "!:",
        "BFC",
        "CSG_MESH",
        "CONST",
        "=",
        "x",
        "-x",
        "1e999",
        "-",
        ".",
        "\"",
        "START",
        "PLANAR",
        "0x2",
        "\u{1F9F1}",
        "\t",
        "PNG",
        "(((",
        "1/0",
        "NaN",
        "!DATA",
    ];
    let mut state = 1u32;
    let mut text = String::new();
    for _ in 0..20_000 {
        for _ in 0..state % 17 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            text.push_str(pieces[(state >> 16) as usize % pieces.len()]);
            text.push(' ');
        }
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        text.push('\n');
    }
    assert_eq!(Document::read(text.as_bytes()).write(), text.as_bytes());
}

#[test]
fn a_reshaped_line_says_the_same_as_a_written_one() {
    let document = Document::read(b"3 4 0 0 0 1 0 0 0 1 0\r\n0 !LPE CONST a = 5\n2 24 $a 0 0 0 0 0");
    let Meaning::Shape(shape) = meaning("4 1 0 0 0 1.50 0 0 1 1 0 0 1 0") else { panic!("not a shape") };
    let ids: Vec<_> = document.lines().map(|line| line.id()).collect();
    let lone = document.apply(&[Change::Reshape(ids[0], shape.clone())].into_iter().collect()).unwrap().document;
    assert_eq!(lone.text(), "4 1 0 0 0 1.5 0 0 1 1 0 0 1 0\r\n0 !LPE CONST a = 5\n2 24 $a 0 0 0 0 0");
    assert_eq!(lone.difference(&document).changed, [ids[0]]);
    let mixed = [Change::Reshape(ids[2], shape), Change::Remove(ids[1])].into_iter().collect();
    let mixed = document.apply(&mixed).unwrap().document;
    assert_eq!(mixed.text(), "3 4 0 0 0 1 0 0 0 1 0\r\n4 1 0 0 0 1.5 0 0 1 1 0 0 1 0");
}

#[test]
fn lines_of_a_document_are_found_in_another_one_of_the_same_part() {
    let part = Document::parse("a\nb\nc\nd");
    let [_, b, c, _] = [0, 1, 2, 3].map(|at| part.line_at(at).unwrap().id());
    let new = vec!["x".to_owned(), "y".to_owned()];
    let edit = [Change::Replace(b, "B".into()), Change::Insert(Place::After(b), new), Change::Remove(c)];
    // a B x y d
    let shown = part.apply(&edit.into_iter().collect()).unwrap().document;
    let found = |start, end| part.positions_from(&shown, start..end);
    assert_eq!(found(1, 2), 1..2, "a line that says something else");
    assert_eq!(found(4, 5), 3..4, "a line behind others that are gone or new");
    assert_eq!(found(2, 4), 2..2, "new lines have no place of their own");
    assert_eq!(found(1, 3), 1..2, "a line and a new one");
    assert_eq!(found(0, 5), 0..4, "everything");
    assert_eq!(shown.positions_from(&part, 2..3), 2..2, "a line that is gone");
    assert_eq!(part.positions_from(&part, 1..3), 1..3);
}
