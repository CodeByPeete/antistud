use serde::{Deserialize, Serialize};

/// How surfaces are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FaceStyle {
    /// In their own colours.
    #[default]
    Own,
    /// Every shape in a colour of its own.
    RandomShapes,
    /// Every subpart in a colour of its own.
    RandomSubparts,
    /// Front and back in two colours.
    Sides,
    /// Backs in red.
    MarkedBack,
    /// Only fronts.
    FrontOnly,
    /// How far quads are from flat.
    Flatness,
    /// How much the surface bulges.
    Bulges,
    /// As the standard says: with materials and pictures.
    Real,
    /// Not at all, with their borders instead.
    Wireframe,
}

impl FaceStyle {
    /// All, with the command that chooses it.
    pub const ALL: [(Self, &str); 10] = [
        (Self::Own, "faces-own"),
        (Self::RandomShapes, "faces-random"),
        (Self::Sides, "faces-sides"),
        (Self::MarkedBack, "faces-marked-back"),
        (Self::FrontOnly, "faces-fronts"),
        (Self::Flatness, "faces-flatness"),
        (Self::Bulges, "faces-bulges"),
        (Self::Wireframe, "faces-wireframe"),
        (Self::RandomSubparts, "faces-random-subparts"),
        (Self::Real, "faces-real"),
    ];
}

/// Which edges are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineStyle {
    /// Conditional lines only where they should be seen from here.
    #[default]
    AsSeen,
    /// All, with every conditional line.
    All,
    /// No conditional lines.
    Edges,
    /// Conditional lines coloured by whether they are, were or never were seen.
    Conditional,
    /// As seen, but black.
    Black,
    /// None.
    Hidden,
}

impl LineStyle {
    /// All, with the command that chooses it.
    pub const ALL: [(Self, &str); 6] = [
        (Self::AsSeen, "lines-as-seen"),
        (Self::All, "lines-all"),
        (Self::Edges, "lines-edges"),
        (Self::Conditional, "lines-conditional"),
        (Self::Black, "lines-black"),
        (Self::Hidden, "lines-none"),
    ];
}

/// What a view shows, and how.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    /// How surfaces are shown.
    pub faces: FaceStyle,
    /// Which edges are shown.
    pub lines: LineStyle,
    /// Whether light falls on the part.
    pub lit: bool,
    /// Whether round surfaces look round.
    pub smooth: bool,
    /// Whether points are shown.
    pub points: bool,
    /// Whether points behind surfaces are shown and can be selected.
    pub covered_points: bool,
    /// Whether the control points of conditional lines are shown.
    pub control_points: bool,
    /// Whether surfaces of the part have borders.
    pub borders: bool,
    /// Whether surfaces of its subparts have borders too.
    pub inner_borders: bool,
    /// Whether studs have their logo.
    pub logos: bool,
    /// Whether subparts without content are shown as boxes.
    pub empty_subparts: bool,
    /// Whether background pictures are shown.
    pub pictures: bool,
    /// Whether the part stands on a baseplate.
    pub floor: bool,
    /// Whether there is a grid behind the part.
    pub grid: bool,
    /// Whether there are grids in space, through the handles.
    pub space_grid: bool,
    /// How far the lines of the grid are apart, compared with the usual distance.
    pub grid_scale: f64,
    /// Whether the origin is marked.
    pub origin: bool,
    /// Whether small axes show the directions.
    pub axes: bool,
    /// Whether they are in the middle and not in the corner.
    pub axes_in_middle: bool,
    /// Whether they have letters.
    pub axis_letters: bool,
    /// Whether there are rulers.
    pub rulers: bool,
    /// Whether the view is drawn for glasses in red and cyan.
    pub stereo: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            faces: FaceStyle::Own,
            lines: LineStyle::AsSeen,
            lit: true,
            smooth: true,
            points: false,
            covered_points: false,
            control_points: false,
            borders: false,
            inner_borders: false,
            logos: false,
            empty_subparts: true,
            pictures: true,
            floor: true,
            grid: false,
            space_grid: false,
            grid_scale: 1.0,
            origin: false,
            axes: false,
            axes_in_middle: false,
            axis_letters: true,
            rulers: false,
            stereo: false,
        }
    }
}
