use serde::{Deserialize, Serialize};

/// Red, green and blue from 0 to 1.
pub type Tone = [f32; 3];

/// Finds one of the colours of a theme.
pub type ToneOf = fn(&mut Theme) -> &mut Tone;

/// Finds one of the colours of the text.
pub type InkOf = fn(&mut TextTheme) -> &mut Option<Tone>;

/// The colours that belong to the screen and not to the part.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// What is behind everything.
    pub background: Tone,
    /// Lines and points that must be seen on the background.
    pub ink: Tone,
    /// Numbers and words on it.
    pub words: Tone,
    /// The grid.
    pub grid: Tone,
    /// The baseplate.
    pub floor: Tone,
    /// What is held.
    pub held: Tone,
    /// Points that are held.
    pub held_point: Tone,
    /// What would come into being.
    pub preview: Tone,
    /// The rectangle that selects everything in it.
    pub band: Tone,
    /// Lines on held surfaces.
    pub on_held: Tone,
    /// Front sides, where sides are told apart.
    pub front: Tone,
    /// Back sides.
    pub back: Tone,
    /// Surfaces whose front isn't known.
    pub unknown: Tone,
    /// Points.
    pub point: Tone,
    /// Borders of surfaces.
    pub border: Tone,
    /// Conditional lines that were seen from some direction.
    pub was_seen: Tone,
    /// Conditional lines that were never seen so far.
    pub never_seen: Tone,
    /// The control points of a held conditional line, and the lines to them.
    pub control: Tone,
    /// The three axes.
    pub axes: [Tone; 3],
    /// The handles along them.
    pub handles: [Tone; 3],
    /// The handle that the pointer has.
    pub grip: Tone,
    /// The light: from above, from the side, and where something shines.
    pub lights: [Tone; 3],
    /// The text.
    pub text: TextTheme,
}

/// Colours of the text that the user chose. The others are those of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextTheme {
    /// What is behind it.
    pub background: Option<Tone>,
    /// Everything that has no other colour.
    pub ink: Option<Tone>,
    /// Lines that the views don't show.
    pub hidden: Option<Tone>,
    /// What is behind selected lines.
    pub held: Option<Tone>,
    /// What is behind the line with the cursor.
    pub current: Option<Tone>,
    /// What is behind marked words.
    pub marked: Option<Tone>,
    /// Remarks.
    pub remark: Option<Tone>,
    /// The number of the kind of a line.
    pub kind: Option<Tone>,
    /// The same for a quad.
    pub quad: Option<Tone>,
    /// The number of a colour.
    pub colour: Option<Tone>,
    /// The first point and every second one after it.
    pub point: Option<Tone>,
    /// The points between them.
    pub other_point: Option<Tone>,
    /// Words with a meaning.
    pub word: Option<Tone>,
    /// Names of files.
    pub file: Option<Tone>,
    /// The frame around numbers that belong together.
    pub frame: Option<Tone>,
    /// The line below a hint.
    pub hint: Option<Tone>,
    /// The line below a warning.
    pub warning: Option<Tone>,
    /// The line below an error.
    pub error: Option<Tone>,
}

impl TextTheme {
    /// All colours with their names and those of their styles.
    pub const INKS: [(&str, &str, InkOf); 18] = [
        ("Background of the text", "text-background", |text| &mut text.background),
        ("Letters and numbers", "text-ink", |text| &mut text.ink),
        ("Hidden lines", "text-hidden", |text| &mut text.hidden),
        ("Behind selected lines", "text-held", |text| &mut text.held),
        ("Behind the line with the cursor", "text-current", |text| &mut text.current),
        ("Behind marked words", "text-marked", |text| &mut text.marked),
        ("Remarks", "text-remark", |text| &mut text.remark),
        ("Kind of a line", "text-kind", |text| &mut text.kind),
        ("Kind of a quad", "text-quad", |text| &mut text.quad),
        ("Colour numbers", "text-colour", |text| &mut text.colour),
        ("First and third point", "text-point", |text| &mut text.point),
        ("Second and fourth point", "text-other-point", |text| &mut text.other_point),
        ("Words with a meaning", "text-word", |text| &mut text.word),
        ("Names of files", "text-file", |text| &mut text.file),
        ("Frame around numbers that belong together", "text-frame", |text| &mut text.frame),
        ("Hints", "text-hint", |text| &mut text.hint),
        ("Warnings", "text-warning", |text| &mut text.warning),
        ("Errors", "text-error", |text| &mut text.error),
    ];
}

impl Theme {
    /// For a bright background.
    pub const LIGHT: Self = Self {
        background: [0.992, 0.992, 0.988],
        ink: [0.106, 0.11, 0.118],
        words: [0.106, 0.11, 0.118],
        grid: [0.106, 0.11, 0.118],
        floor: [0.106, 0.11, 0.118],
        held: [0.98, 0.784, 0.04],
        held_point: [0.98, 0.784, 0.04],
        preview: [0.98, 0.784, 0.04],
        band: [0.98, 0.784, 0.04],
        on_held: [0.106, 0.11, 0.118],
        front: [0.2, 0.62, 0.36],
        back: [0.8, 0.22, 0.18],
        unknown: [0.25, 0.42, 0.8],
        point: [0.106, 0.11, 0.118],
        border: [0.106, 0.11, 0.118],
        was_seen: [0.553, 0.22, 1.0],
        never_seen: [1.0, 0.44, 0.1],
        control: [0.85, 0.42, 0.04],
        axes: [[0.761, 0.153, 0.106], [0.141, 0.439, 0.29], [0.169, 0.384, 0.69]],
        handles: [[0.761, 0.153, 0.106], [0.141, 0.439, 0.29], [0.169, 0.384, 0.69]],
        grip: [0.98, 0.784, 0.04],
        lights: [[1.0; 3]; 3],
        text: TextTheme {
            background: None,
            ink: None,
            hidden: None,
            held: None,
            current: None,
            marked: None,
            remark: None,
            kind: None,
            quad: None,
            colour: None,
            point: None,
            other_point: None,
            word: None,
            file: None,
            frame: None,
            hint: None,
            warning: None,
            error: None,
        },
    };

    /// For a dark background.
    pub const DARK: Self = Self {
        background: [0.063, 0.067, 0.075],
        ink: [0.93, 0.93, 0.94],
        words: [0.93, 0.93, 0.94],
        grid: [0.93, 0.93, 0.94],
        floor: [0.93, 0.93, 0.94],
        point: [0.93, 0.93, 0.94],
        border: [0.93, 0.93, 0.94],
        axes: [[1.0, 0.518, 0.471], [0.475, 0.788, 0.604], [0.525, 0.694, 0.941]],
        handles: [[1.0, 0.518, 0.471], [0.475, 0.788, 0.604], [0.525, 0.694, 0.941]],
        ..Self::LIGHT
    };

    /// The colours of what the page writes on the background, and of what is less important there: the words and
    /// something paler, as long as both can be read.
    pub fn told(&self) -> [Tone; 2] {
        /// What people with weak eyes still can read, by the rules of the W3C for pages.
        const READABLE: f64 = 4.5;
        /// How much of its colour what is less important keeps. The rest is background.
        const PALER: f32 = 0.66;
        let is_readable = |tone: &Tone| contrast(*tone, self.background) >= READABLE;
        // One of the last two always can be.
        let inks = [self.words, Self::LIGHT.words, Self::DARK.words, [0.0; 3], [1.0; 3]];
        let ink = inks.into_iter().find(is_readable).unwrap_or(self.words);
        let mixed = |share: f32| {
            let part = |at: usize| ink[at] * share + self.background[at] * (1.0 - share);
            [part(0), part(1), part(2)]
        };
        let mut pale = (0..).map(|step| PALER + 0.05 * step as f32).take_while(|share| *share < 1.0).map(mixed);
        [ink, pale.find(is_readable).unwrap_or(ink)]
    }

    /// All colours of the views with their names, those together that are seen together.
    pub const TONES: [(&str, &[(&str, ToneOf)]); 6] = [
        (
            "Around the part",
            &[
                ("Background", |theme| &mut theme.background),
                ("Numbers and words", |theme| &mut theme.words),
                ("Grid", |theme| &mut theme.grid),
                ("Baseplate", |theme| &mut theme.floor),
                ("X axis", |theme| &mut theme.axes[0]),
                ("Y axis", |theme| &mut theme.axes[1]),
                ("Z axis", |theme| &mut theme.axes[2]),
            ],
        ),
        (
            "Selected and new",
            &[
                ("Selected", |theme| &mut theme.held),
                ("Selected points", |theme| &mut theme.held_point),
                ("Edge around what is selected", |theme| &mut theme.on_held),
                ("Control points", |theme| &mut theme.control),
                ("Rectangle that selects", |theme| &mut theme.band),
                ("What a tool would do", |theme| &mut theme.preview),
            ],
        ),
        (
            "Handles",
            &[
                ("X handle", |theme| &mut theme.handles[0]),
                ("Y handle", |theme| &mut theme.handles[1]),
                ("Z handle", |theme| &mut theme.handles[2]),
                ("Handle that is used", |theme| &mut theme.grip),
            ],
        ),
        (
            "Surfaces",
            &[
                ("Fronts", |theme| &mut theme.front),
                ("Backs", |theme| &mut theme.back),
                ("Surfaces without a known front", |theme| &mut theme.unknown),
                ("Borders of surfaces", |theme| &mut theme.border),
            ],
        ),
        (
            "Lines and points",
            &[
                ("Lines on the background", |theme| &mut theme.ink),
                ("Points", |theme| &mut theme.point),
                ("Conditional lines that were seen", |theme| &mut theme.was_seen),
                ("Conditional lines that were never seen", |theme| &mut theme.never_seen),
            ],
        ),
        (
            "Light",
            &[
                ("From above", |theme| &mut theme.lights[0]),
                ("From the side", |theme| &mut theme.lights[1]),
                ("Shine", |theme| &mut theme.lights[2]),
            ],
        ),
    ];
}

/// How well two colours can be told apart, from 1 to 21, as the W3C defines it for pages.
fn contrast(a: Tone, b: Tone) -> f64 {
    let light = |tone: Tone| {
        let linear = |part: f32| {
            let part = f64::from(part);
            if part <= 0.040_45 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(tone[0]) + 0.7152 * linear(tone[1]) + 0.0722 * linear(tone[2])
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

impl Default for Theme {
    fn default() -> Self {
        Self::LIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_told_can_be_read_on_every_background() {
        let steps = || (0..=8).map(|step| step as f32 / 8.0);
        for theme in [Theme::LIGHT, Theme::DARK] {
            assert_eq!(theme.told()[0], theme.words, "the usual colours can be");
            for background in steps().flat_map(|r| steps().flat_map(move |g| steps().map(move |b| [r, g, b]))) {
                let told = Theme { background, ..theme }.told();
                assert!(told.iter().all(|tone| contrast(*tone, background) >= 4.5), "{told:?} on {background:?}");
            }
        }
        assert!((contrast([0.0; 3], [1.0; 3]) - 21.0).abs() < 1e-9);
    }
}
