use mesh::Vector;

/// `0 !TEXMAP …`
#[derive(Clone, Debug, PartialEq)]
pub enum TextureLine {
    /// The picture is on everything up to the end.
    Start(Projection),
    /// The picture is on the next element only.
    Next(Projection),
    /// What follows is for programs that can't show the picture.
    Fallback,
    /// Without picture again.
    End,
}

/// How a picture is put on surfaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    /// From which shape it is projected.
    pub method: Method,
    /// Three points that place it. Their meaning depends on the method.
    pub points: [Vector<f32>; 3],
    /// The file name of the picture.
    pub picture: String,
    /// The file name of a picture that says where the surface shines.
    pub gloss: Option<String>,
}

/// The shape a picture is projected from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    /// From a flat sheet: the points are its origin, the end of its width and the end of its height.
    Planar,
    /// From a tube: the points are the middle of its bottom and of its top, and the direction of the picture's middle.
    Cylindrical {
        /// How much of the way around the picture covers, in degrees.
        angle: f32,
    },
    /// From a ball: the points are its centre, the direction of the picture's middle, and one in the upright plane.
    Spherical {
        /// How much of the way around the picture covers, in degrees.
        across: f32,
        /// How much of the way from top to bottom it covers, in degrees.
        along: f32,
    },
}

impl TextureLine {
    /// Reads the words after `0 !TEXMAP`. `line` is the whole line.
    pub(crate) fn parse(words: &[&str], line: &str) -> Option<Self> {
        let (make, rest): (fn(Projection) -> Self, _) = match words {
            ["END"] => return Some(Self::End),
            ["FALLBACK"] => return Some(Self::Fallback),
            ["START", rest @ ..] => (Self::Start, rest),
            ["NEXT", rest @ ..] => (Self::Next, rest),
            _ => return None,
        };
        let number = |at: usize| rest.get(at)?.parse::<f32>().ok().filter(|value| value.is_finite());
        let angle = |at| number(at).filter(|angle| (0.0..=720.0).contains(angle) && *angle > 0.0);
        let (method, count) = match *rest.first()? {
            "PLANAR" => (Method::Planar, 10),
            "CYLINDRICAL" => (Method::Cylindrical { angle: angle(10)? }, 11),
            "SPHERICAL" => (Method::Spherical { across: angle(10)?, along: angle(11)? }, 12),
            _ => return None,
        };
        let point = |at| Some(Vector::new(number(at)?, number(at + 1)?, number(at + 2)?));
        let points = [point(1)?, point(4)?, point(7)?];
        let names = after_words(line, 3 + count)?;
        let (picture, rest) = name(names)?;
        let gloss = rest.trim_start().strip_prefix("GLOSSMAP").and_then(name).map(|(gloss, _)| gloss.to_owned());
        Some(make(Projection { method, points, picture: picture.to_owned(), gloss }))
    }
}

/// What is left of a line behind this many words.
fn after_words(line: &str, count: usize) -> Option<&str> {
    let mut rest = line.trim_start();
    for _ in 0..count {
        rest = rest[rest.find(|c: char| c.is_ascii_whitespace())?..].trim_start();
    }
    Some(rest)
}

/// Splits off a name, which has quotes around it if it contains spaces.
fn name(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let (name, rest) = match text.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
        None => text.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((text, "")),
    };
    (!name.is_empty()).then_some((name, rest))
}
