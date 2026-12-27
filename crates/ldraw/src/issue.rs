use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Document, HeaderField, LineId};

/// How bad an [`Issue`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Something isn't drawn, or not as meant.
    Error,
    /// It works here, but not everywhere or not well.
    Warning,
    /// The library wants it written in another way.
    Hint,
}

/// What can be done about an [`Issue`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repair {
    /// Only a person can tell.
    None,
    /// The words for a repair that only takes away what nobody sees.
    Safe(&'static str),
    /// The words for a repair after which something is gone that somebody may want. "Fix all" leaves it out.
    Loses(&'static str),
}

impl Repair {
    /// The words for it, if there is one.
    pub const fn words(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Safe(words) | Self::Loses(words) => Some(words),
        }
    }
}

macro_rules! kinds {
    ($($(#[$about:meta])* $kind:ident $code:literal $severity:ident $words:literal, $repair:expr;)*) => {
        /// What is wrong. Every kind has one meaning and one repair.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum IssueKind { $($(#[$about])* $kind,)* }

        impl IssueKind {
            /// All kinds, in the order in which they are repaired and listed.
            pub const ALL: &[Self] = &[$(Self::$kind,)*];

            /// Its lasting name.
            pub const fn id(self) -> &'static str {
                match self { $(Self::$kind => stringify!($kind),)* }
            }

            /// The codes that the original program has for it.
            pub const fn formerly(self) -> &'static str {
                match self { $(Self::$kind => $code,)* }
            }

            /// How bad it is.
            pub const fn severity(self) -> Severity {
                match self { $(Self::$kind => Severity::$severity,)* }
            }

            /// What can be done about it.
            pub const fn repair(self) -> Repair {
                match self { $(Self::$kind => $repair,)* }
            }

            /// What people read about several of them.
            pub fn summary(self) -> String {
                self.words().replace("{}", "…")
            }

            /// What people read, with `{}` where the detail goes.
            const fn words(self) -> &'static str {
                match self { $(Self::$kind => $words,)* }
            }
        }
    };
}

use Repair::{Loses, None as Nothing, Safe};

kinds! {
    /// The line doesn't start with a line type.
    NoLineType "E0D" Error "This isn't a line of a part file", Loses("Remove");
    /// There is no such line type.
    UnknownLineType "E99" Error "There is no line type {}", Nothing;
    /// Too few or too many words.
    WordCount "E47" Error "The line has {} values", Safe("Make it fit");
    /// The colour means nothing.
    Colour "E99" Error "There is no such colour", Nothing;
    /// Something is no number.
    Number "E99" Error "Something here isn't a number", Nothing;
    /// A file name with the wrong stroke.
    Slash "E05" Error "File names have \\ and not /", Safe("Use \\");
    /// The file is part of itself.
    Circular "E01" Error "This file uses itself", Loses("Remove");
    /// The matrix flattens the file.
    Flattened "E02" Error "The matrix leaves nothing of the subpart", Safe("Restore the lost axis");
    /// No such file.
    MissingFile "E01" Error "This file doesn't exist", Loses("Remove");
    /// The file only says where its content is now.
    Moved "E2A" Error "This file has moved", Safe("Use the new file");
    /// Two points of a line or triangle are the same.
    SamePoints "E0D" Error "Two of its points are the same", Safe("Remove");
    /// Both control points are the same.
    SameControls "E05" Error "Both control points are the same, so it always shows", Safe("Make it an edge");
    /// A triangle without a surface.
    CornersInLine "E01" Error "All corners are on one line", Safe("Remove");
    /// Two corners of a quad are the same.
    SameCorners "E44" Error "Two of its corners are the same", Safe("Leave one out");
    /// The edges of a quad cross.
    Crossed "E41 E42" Error "Its edges cross", Safe("Uncross");
    /// A corner points inwards.
    Concave "E04" Error "One corner points inwards", Safe("Split in two");
    /// The quad isn't flat at all.
    Bent "E24" Error "It is bent by {}°", Safe("Split in two");
    /// Three corners of a quad are on one line.
    FlatCorner "E34" Error "Three corners are on one line", Safe("Make triangles");
    /// `INVERTNEXT` before something that isn't a reference.
    InvertsNothing "E0D" Error "No subpart follows that it could turn inside out", Safe("Remove");
    /// `INVERTNEXT` before a file without thickness.
    InvertsFlat "E0A E0B E0C" Error "A flat subpart can't be turned inside out", Safe("Mirror it instead");
    /// A mistake in a texture command.
    Texture "E99" Error "The texture command has a mistake", Nothing;
    /// `0 !DATA` without a name.
    UnnamedPicture "E99" Error "The picture has no name", Nothing;
    /// The same thing twice.
    Copy "E01" Error "The same is already on line {}", Safe("Remove copy");
    /// A conditional line that never shows.
    NeverSeen "E01" Error "Its control points are on opposite sides, so it never shows", Safe("Remove");
    /// A note that a file was put in here.
    InliningTrace "W01" Warning "A trace of inlining", Safe("Remove");
    /// A space in a file name.
    NameWithSpace "W01" Warning "The file name has a space", Nothing;
    /// A command of this program.
    OwnCommand "W0D" Warning "Other programs don't know this command", Loses("Remove");
    /// A note for later.
    ToDo "WFF" Warning "To do: {}", Loses("Done");
    /// A single point.
    OwnPoint "WFE" Warning "A single point at {}", Loses("Remove");
    /// A name for a number.
    Constant "WC0" Warning "Other programs don't know the name {}", Loses("Write the value");
    /// `CERTIFY` where it doesn't belong.
    CertifiesClipping "W0B W0C" Warning "CERTIFY doesn't belong here", Safe("Take it out");
    /// Fronts that are seen clockwise.
    Clockwise "W99" Warning "Corners should go counter-clockwise around the front", Nothing;
    /// A colour made of two others.
    MixedColour "WDC" Warning "The colour is mixed from two others", Safe("Write the mix");
    /// Capital letters in a file name.
    UpperCase "WCC" Warning "File names have small letters only", Safe("Use small letters");
    /// A flat file is made thicker, which does nothing.
    StretchedFlat "W02 W03 W04" Warning "A flat subpart is stretched along {}, where it has no size",
        Safe("Don't stretch");
    /// A file without content.
    EmptyFile "WEF" Warning "The file draws nothing", Nothing;
    /// The quad is nearly flat.
    SlightlyBent "W24" Warning "It is bent by {}°", Safe("Split in two");
    /// Numbers with an exponent.
    Exponent "HFE" Hint "A number is written with an exponent", Safe("Write it out");
    /// A comment with one stroke.
    CommentStroke "HC0" Hint "Comments begin with //", Safe("Use //");
    /// An edge in another colour than 24.
    EdgeColour "HC1" Hint "Edges have colour 24", Safe("Use 24");
    /// A surface in the colour of edges.
    FaceColour "HC2" Hint "Only edges have colour 24", Safe("Use 16");
    /// Bodies that others can't see yet.
    UnfinishedSolid "H42" Hint "Other programs can't show the solid {}", Nothing;
    /// A line that the header needs.
    Missing "H00 H10 H20 H30 H40 H60" Hint "There is no {}", Safe("Add");
    /// A line of the header that says nothing known.
    Invalid "H10 H20 H30 H40" Hint "This isn't a valid {}", Safe("Correct it");
    /// A line that may only be there once.
    Double "H11 H21 H33 H41 H61 H71 H91 H93" Hint "There is another {}", Safe("Remove");
    /// Text in the header that isn't part of it.
    StrayLine "H02" Hint "This doesn't belong in the header", Safe("Make it a comment");
    /// The kind of a file that isn't in the library.
    NotUnofficial "H31" Hint "A changed part is unofficial until it is reviewed", Safe("Mark as unofficial");
    /// An unofficial file with a release.
    ReleasedUnofficial "H32" Hint "An unofficial part belongs to no release", Safe("Take it out");
    /// The kind of file doesn't go with its name.
    KindUnlikeName "H33" Hint "The kind doesn't go with the file name", Safe("Change the kind");
    /// The name doesn't go with the kind of file.
    NameUnlikeKind "H34" Hint "The file name doesn't go with the kind", Safe("Change the name");
    /// The title of a subpart.
    Tilde "HD3" Hint "The title of a subpart begins with one ~", Safe("Use one ~");
    /// A line of the header in the wrong place.
    Misplaced "H12 H22 H34 H42 H52 H62 H72 H82 H92 H94 HA2 HB2" Hint "The {} stands in the wrong place",
        Safe("Put in order");
    /// Lines that belong together.
    Split "H51 H81 HA1 HB1" Hint "The {} is in several places", Safe("Put in order");
    /// The history goes from old to new.
    HistoryOrder "HA3" Hint "This is older than the line before", Safe("Sort by date");
}

/// What else there is to say about an [`Issue`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Detail {
    /// Nothing.
    #[default]
    None,
    /// A name, a number or a text.
    Text(String),
    /// The line that says the same.
    Line(LineId),
    /// The axis with this number.
    Axis(usize),
    /// The corner with this number has to change places with the next one.
    Swap(usize),
    /// The line of the header.
    Field(HeaderField),
}

impl fmt::Display for Detail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None | Self::Line(_) | Self::Swap(_) => Ok(()),
            Self::Text(text) => f.write_str(text),
            Self::Axis(axis) => f.write_str(["X", "Y", "Z"][*axis]),
            Self::Field(field) => f.write_str(field.words()),
        }
    }
}

/// Something that is wrong with a part, or could be better.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    /// What it is.
    pub kind: IssueKind,
    /// Where it is. Nothing if a line is missing.
    pub line: Option<LineId>,
    /// What else there is to say.
    pub detail: Detail,
}

impl Issue {
    /// What people read. `document` is the one it was found in.
    pub fn words(&self, document: &Document) -> String {
        let detail = match &self.detail {
            Detail::Line(line) => (document.position(*line).unwrap_or_default() + 1).to_string(),
            detail => detail.to_string(),
        };
        self.kind.words().replace("{}", &detail)
    }
}
