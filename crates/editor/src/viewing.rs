use std::collections::BTreeMap;
use viewport::{
    Area, Camera, Direction, FaceMode, Frame, Layout, SteeringKind, USUAL_SCALE, ViewCount, Viewpoint, zoomed,
};

use ldraw::primitive::Quality;
use ldraw::{Colour, LineId};
use serde::{Deserialize, Serialize};
use tools::adding::Rules;
use tools::{Growth, Kinds, Setup, Snap};

use crate::settings::known;
use crate::{Adding, Display, Editor, Handling, LineStyle, PartId, Span, Theme};

/// How the user looks at parts and works on them by hand: what is shown, from where, what the pointer does, and how the
/// page is arranged. It says nothing about the parts themselves. What only counts for the open parts isn't stored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Viewing {
    /// The views, named by their place in this list.
    pub eyes: Vec<Eye>,
    /// How they share the room.
    pub layout: Layout,
    /// The view that was used last.
    pub active: usize,
    /// What the main colour looks like.
    pub main: Colour,
    /// How wide edges are, in pixels. 0 hides them.
    pub line_width: f32,
    /// Whether round primitives are drawn with finer curves than their files have.
    pub is_finer: bool,
    /// How many edges circles have then.
    pub quality: Quality,
    /// What the pointer selects.
    #[serde(deserialize_with = "known")]
    pub aim: Aim,
    /// Which kinds can be selected.
    pub kinds: Kinds,
    /// Whether the pointer goes through transparent surfaces. Then what comes from other files is transparent too.
    #[serde(skip)]
    pub sees_through: bool,
    /// How a selection grows.
    pub growth: Growth,
    /// What dragging does.
    #[serde(deserialize_with = "known")]
    pub act: Act,
    /// How far each step of a movement goes.
    pub snap: Snap,
    /// How the handles are used.
    pub handling: Handling,
    /// What each tool was set to last, without what depends on the part.
    pub tools: BTreeMap<String, Setup>,
    /// How new shapes are made.
    pub rules: Rules,
    /// Points that are nearer to each other on the screen than this many pixels count as one while something is added.
    pub merge_distance: Option<u16>,
    /// The shape that is being added.
    #[serde(skip)]
    pub adding: Option<Adding>,
    /// The picture whose size the user is about to show, by something on it that has a known length.
    #[serde(skip)]
    pub measuring: Option<LineId>,
    /// Which places of the page are open.
    pub places: Places,
    /// What the other views do as well when one moves.
    pub shared: Shared,
    /// How the mouse is used.
    pub mouse: Mouse,
    /// The unit in which places are told.
    #[serde(deserialize_with = "known")]
    pub unit: Unit,
    /// Colours that differ from the usual ones, for a bright and for a dark page.
    pub themes: [Theme; 2],
    /// What the place of the text shows.
    #[serde(skip)]
    pub writing: Writing,
    /// The part that all views were told to show last.
    #[serde(skip)]
    told: Option<PartId>,
}

/// One view of a part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Eye {
    /// From where the part is seen. Only the direction is stored, and only if it has a name.
    #[serde(with = "direction")]
    pub camera: Camera,
    /// What is shown.
    pub display: Display,
    /// Whether the direction can't be changed.
    #[serde(skip)]
    pub is_locked: bool,
    /// The part it shows.
    #[serde(skip)]
    pub part: Option<PartId>,
    /// Whether it stays with its part, whichever part is worked on.
    #[serde(skip)]
    pub stays: bool,
    /// Whether the part should be fitted into it as soon as its size is known.
    #[serde(skip)]
    pub needs_fit: bool,
    /// The camera and the size of the view when the part was fitted into it. As long as nobody moves the camera, the
    /// part is fitted again when the size changes.
    #[serde(skip)]
    fitted: Option<(Camera, Area)>,
    /// How it showed the other open parts.
    #[serde(skip)]
    seen: BTreeMap<PartId, Self>,
}

/// What happens in all views of a part together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shared {
    /// They show the same place in the middle.
    pub position: bool,
    /// Everything is as large in one as in the others.
    pub zoom: bool,
}

/// How the mouse is used in the views.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mouse {
    /// Whether the right button turns and the middle one moves, and not the other way round.
    pub swaps_buttons: bool,
    /// Whether turning the wheel away makes everything larger, and not smaller.
    pub inverts_wheel: bool,
    /// Whether the picture moves while the pointer rests at a border.
    pub scrolls_at_borders: bool,
    /// Whether the right button drops the points of the shape that is being added.
    pub cancels_adding: bool,
}

/// A unit of length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    /// The unit of parts.
    #[default]
    Ldu,
    /// How wide a stud is with its distance to the next one: 20 LDU.
    Studs,
    /// 2.5 LDU.
    Millimetres,
}

impl Unit {
    /// All, with what people read and how many of them one LDU has.
    const ALL: [(Self, &str, f64); 3] =
        [(Self::Ldu, "LDU", 1.0), (Self::Studs, "studs", 0.05), (Self::Millimetres, "mm", 0.4)];

    /// What people read.
    pub const fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    /// How many of these one LDU has.
    pub const fn per_ldu(self) -> f64 {
        Self::ALL[self as usize].2
    }

    /// The one after it.
    pub const fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()].0
    }
}

impl Mouse {
    /// What dragging with a button does to the camera: the middle one, or the right one.
    pub fn steering(self, is_middle: bool) -> SteeringKind {
        if is_middle == self.swaps_buttons { SteeringKind::Pan } else { SteeringKind::Turn }
    }
}

/// Stores a camera by the name of its direction. One without a name becomes a corner, as in the original.
mod direction {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{Camera, USUAL_SCALE, Viewpoint};

    pub fn serialize<S: Serializer>(camera: &Camera, to: S) -> Result<S::Ok, S::Error> {
        Viewpoint::of(camera).unwrap_or(Viewpoint::FrontTopRight).serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Camera, D::Error> {
        Ok(Viewpoint::deserialize(from).unwrap_or(Viewpoint::FrontTopRight).camera(USUAL_SCALE))
    }
}

/// What dragging does with what is selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    /// Nothing: it selects.
    #[default]
    Select,
    /// Moves it.
    Move,
    /// Turns it.
    Rotate,
    /// Makes it larger or smaller.
    Scale,
    /// Has handles for all three.
    All,
}

/// What the pointer is looking for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aim {
    /// Points.
    Points,
    /// Edges, conditional lines and distances.
    Edges,
    /// Surfaces and angles.
    #[default]
    Faces,
    /// Used files.
    Subparts,
}

/// What the place of the text shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Writing {
    /// Which side of what is written.
    pub tab: Tab,
    /// The how manieth search for text this is, if one is open.
    pub search: Option<u32>,
    /// What the page has to show next. It forgets this once it is done.
    pub show: Option<Show>,
    /// A line that the page has to scroll to, if it isn't seen already. It forgets this too.
    pub reveal: Option<usize>,
}

/// The sides of what is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The lines.
    #[default]
    Text,
    /// What the first lines tell about the part.
    Header,
    /// What is wrong.
    Problems,
}

/// Some text that is to be selected and seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Show {
    /// Where it is, with the place to look at last.
    pub spans: Vec<Span>,
    /// Where the keys go then.
    pub keys: Keys,
}

/// Where the keys go when some text is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    /// Where they went before.
    Stay,
    /// To the text.
    Text,
    /// To the text, with a list of what can be written there.
    Suggestions,
}

impl Show {
    /// Text at one place.
    pub fn new(span: Span, keys: Keys) -> Self {
        Self { spans: vec![span], keys }
    }

    /// The start of a line.
    pub fn line(line: usize) -> Self {
        Self::new(Span::at(line, 0), Keys::Text)
    }
}

/// Which places of the page are open, and how large they are in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Places {
    /// The left side, with what can be taken from.
    pub left: bool,
    /// The right side, with what can be changed.
    pub right: bool,
    /// The views. Without them, the text has all the room.
    pub views: bool,
    /// The text.
    pub text: bool,
    /// Whether the right side shows the tools and not the selection.
    pub tools: bool,
    /// The width of the left side.
    pub left_width: f64,
    /// The width of the right side.
    pub right_width: f64,
    /// Where the text is.
    #[serde(deserialize_with = "known")]
    pub text_side: TextSide,
    /// How much of the room of the views and the text the text has, from 0 to 1.
    pub text_share: f64,
    /// The same before one of both got nearly all of the room.
    pub text_share_before: f64,
    /// How large the letters of the text are, up to [`Places::LARGEST_TEXT`].
    pub text_size: u8,
    /// Which place is open where there is only room for one, below the views.
    #[serde(deserialize_with = "known")]
    pub narrow: NarrowPlace,
}

/// What is shown where there is only room for one place of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NarrowPlace {
    /// The views alone.
    Views,
    /// The left side.
    Library,
    /// The right side.
    #[default]
    Change,
    /// The text, which takes the room of the views as well.
    Text,
}

/// Where the text is, seen from the views.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextSide {
    /// Below.
    #[default]
    Below,
    /// To the left.
    Left,
    /// To the right.
    Right,
}

impl Default for Viewing {
    fn default() -> Self {
        Self {
            eyes: vec![Eye::default()],
            layout: Layout::One(0),
            active: 0,
            main: Colour::Code(7),
            line_width: 1.5,
            is_finer: false,
            quality: Quality::default(),
            aim: Aim::default(),
            kinds: Kinds::default(),
            sees_through: false,
            growth: Growth::default(),
            act: Act::Select,
            snap: Snap::default(),
            handling: Handling::default(),
            tools: BTreeMap::new(),
            rules: Rules::default(),
            merge_distance: Some(7),
            adding: None,
            measuring: None,
            places: Places::default(),
            shared: Shared::default(),
            mouse: Mouse::default(),
            unit: Unit::default(),
            themes: [Theme::LIGHT, Theme::DARK],
            writing: Writing::default(),
            told: None,
        }
    }
}

impl Default for Eye {
    fn default() -> Self {
        Self::from(Viewpoint::FrontTopRight)
    }
}

impl From<Viewpoint> for Eye {
    fn from(viewpoint: Viewpoint) -> Self {
        Self {
            camera: viewpoint.camera(USUAL_SCALE),
            display: Display::default(),
            is_locked: false,
            part: None,
            stays: false,
            needs_fit: true,
            fitted: None,
            seen: BTreeMap::new(),
        }
    }
}

impl Default for Places {
    fn default() -> Self {
        Self {
            left: true,
            right: true,
            views: true,
            text: true,
            tools: false,
            left_width: 224.0,
            right_width: 248.0,
            text_side: TextSide::Below,
            text_share: TextSide::Below.usual_share(),
            text_share_before: TextSide::Below.usual_share(),
            text_size: 0,
            narrow: NarrowPlace::Change,
        }
    }
}

impl TextSide {
    const fn usual_share(self) -> f64 {
        match self {
            Self::Below => 0.26,
            Self::Left | Self::Right => 0.38,
        }
    }
}

impl Places {
    /// The largest size of the letters of the text.
    pub const LARGEST_TEXT: u8 = 2;
    /// The smallest and the largest share of the room that the text can have.
    pub const SHARES: [f64; 2] = [0.05, 0.95];

    fn repaired(self) -> Self {
        let [least, most] = Self::SHARES;
        Self {
            text_share: self.text_share.clamp(least, most),
            text_share_before: self.text_share_before.clamp(least, most),
            text_size: self.text_size.min(Self::LARGEST_TEXT),
            ..self
        }
    }

    /// Puts the text somewhere else, with the usual size.
    pub fn put_text(&mut self, side: TextSide) {
        self.text = true;
        self.text_side = side;
        (self.text_share, self.text_share_before) = (side.usual_share(), side.usual_share());
    }

    /// Gives the text this share of the room, or the one from before if it has it already.
    pub fn share_text(&mut self, share: f64) {
        (self.views, self.text) = (true, true);
        if (self.text_share - share).abs() < 1e-9 {
            self.text_share = self.text_share_before;
        } else {
            (self.text_share_before, self.text_share) = (self.text_share, share);
        }
    }
}

impl Eye {
    /// Whether the part has to be fitted into this area.
    pub(crate) fn wants_fit(&self, area: Area) -> bool {
        self.needs_fit || self.fitted.is_some_and(|(camera, before)| camera == self.camera && before != area)
    }

    /// Shows a part, as it did the last time.
    fn show(&mut self, part: Option<PartId>) {
        if self.part == part {
            return;
        }
        let mut seen = std::mem::take(&mut self.seen);
        let again = part.and_then(|part| seen.remove(&part));
        let next = again.unwrap_or_else(|| Self { is_locked: false, needs_fit: true, ..self.clone() });
        let before = std::mem::replace(self, Self { part, stays: self.stays, seen: BTreeMap::new(), ..next });
        if let Some(id) = before.part {
            seen.insert(id, Self { needs_fit: false, ..before });
        }
        self.seen = seen;
    }
}

/// From where the views of an even layout show a part.
const DIRECTIONS: [Viewpoint; 4] = [Viewpoint::FrontTopRight, Viewpoint::Front, Viewpoint::Top, Viewpoint::Left];
/// More views than this don't fit on any screen.
pub(crate) const MOST_EYES: usize = 16;

impl Viewing {
    /// The view that was used last.
    pub fn eye(&self) -> &Eye {
        &self.eyes[self.active]
    }

    /// The view that was used last, to change it.
    pub fn eye_mut(&mut self) -> &mut Eye {
        &mut self.eyes[self.active]
    }

    /// Where every view is in some room, and from where it shows the part.
    pub fn frames(&self, room: Area) -> Vec<(usize, Frame)> {
        let areas = self.layout.areas(room).into_iter();
        areas.map(|(at, area)| (at, Frame { camera: self.eyes[at].camera, area })).collect()
    }

    /// The view at a point of that room.
    pub fn frame_at(&self, room: Area, [x, y]: [f64; 2]) -> Option<(usize, Frame)> {
        self.frames(room).into_iter().find(|(_, frame)| frame.area.contains(x, y))
    }

    /// Lets the views show the part that is worked on, once after it became another one. Views that stay keep theirs,
    /// except if all stay, as the part must be seen somewhere. Parts that were closed are forgotten.
    pub fn follow(&mut self, editor: &Editor) {
        let is_open = |id: PartId| editor.get(id).is_some();
        for eye in &mut self.eyes {
            eye.seen.retain(|id, _| is_open(*id));
            if !eye.part.is_some_and(is_open) {
                (eye.part, eye.stays) = (None, false);
            }
        }
        let now = editor.part().map(crate::Part::id);
        let is_new = self.tell(now);
        let all_stay = self.eyes.iter().all(|eye| eye.stays);
        for eye in &mut self.eyes {
            if eye.part.is_none() || is_new && (all_stay || !eye.stays) {
                eye.show(now);
            }
        }
    }

    /// Works in a view, and says which part it shows. The other views keep theirs.
    pub fn enter(&mut self, eye: usize) -> Option<PartId> {
        self.active = eye.min(self.eyes.len() - 1);
        let part = self.eye().part;
        self.tell(part.or(self.told));
        part
    }

    /// Notes which part is worked on, and says whether it was another one before. What was begun in that is over.
    fn tell(&mut self, part: Option<PartId>) -> bool {
        let is_new = std::mem::replace(&mut self.told, part) != part;
        if is_new {
            self.measuring = None;
            self.adding = self.adding.take().map(|adding| Adding::new(adding.what));
        }
        is_new
    }

    /// Moves the camera of a view, and what the others share with it. A direction that is locked stays.
    pub fn look(&mut self, eye: usize, camera: Camera) {
        let Some(own) = self.eyes.get_mut(eye) else { return };
        own.camera = Camera { orientation: if own.is_locked { own.camera } else { camera }.orientation, ..camera };
        let (part, shared) = (own.part, self.shared);
        for other in self.eyes.iter_mut().filter(|other| other.part == part) {
            if shared.position {
                other.camera.centre = camera.centre;
            }
            if shared.zoom {
                other.camera.scale = camera.scale;
            }
        }
    }

    /// Looks at the origin from somewhere else, unless the direction is locked.
    pub fn look_from(&mut self, viewpoint: Viewpoint) {
        if !self.eye().is_locked {
            self.look(self.active, viewpoint.camera(self.eye().camera.scale));
        }
    }

    /// Lets a view show the whole part, with the camera that does so in this area.
    pub fn fit(&mut self, eye: usize, camera: Camera, area: Area) {
        self.look(eye, camera);
        let eye = &mut self.eyes[eye];
        (eye.needs_fit, eye.fitted) = (false, Some((camera, area)));
    }

    /// Makes a view larger by some steps, or smaller.
    pub fn zoom(&mut self, eye: usize, steps: f64) {
        self.look(eye, zoomed(self.eyes[eye].camera, steps));
    }

    /// One, two or four views of the same size. The one that was used last comes first, and new ones look from sides
    /// from which no other does.
    pub fn arrange(&mut self, count: ViewCount) {
        self.eyes.rotate_left(std::mem::take(&mut self.active));
        self.eyes.truncate(count as usize);
        while self.eyes.len() < count as usize {
            // One corner tells as much as another.
            let taken: Vec<_> = self.eyes.iter().filter_map(|eye| Some(Viewpoint::of(&eye.camera)?.name())).collect();
            let viewpoint = DIRECTIONS.into_iter().find(|viewpoint| !taken.contains(&viewpoint.name()));
            self.eyes.push(self.new_eye(viewpoint.unwrap_or(Viewpoint::Front)));
        }
        self.layout = Layout::even(count);
        self.places.views = true;
        self.eyes.iter_mut().for_each(|eye| eye.needs_fit = true);
    }

    fn new_eye(&self, viewpoint: Viewpoint) -> Eye {
        Eye { part: self.eye().part, display: self.eye().display.clone(), ..Eye::from(viewpoint) }
    }

    /// Splits the view that was used last in two. The new one shows the part from the front. Says whether there may be
    /// one more.
    pub fn split(&mut self, direction: Direction) -> bool {
        let has_room = self.eyes.len() < MOST_EYES;
        if has_room {
            self.layout.split(self.active, direction, self.eyes.len());
            self.eyes.push(self.new_eye(Viewpoint::Front));
        }
        has_room
    }

    /// The same with up to four new views that show a part in the ways that tell most about it.
    #[must_use]
    pub fn for_review(&self, count: u8) -> Self {
        let usual = Display::default();
        let displays = [
            Display { logos: true, axes: true, axes_in_middle: true, ..usual.clone() },
            Display { faces: FaceMode::RandomShapes, ..usual.clone() },
            Display { lines: LineStyle::Conditional, ..usual.clone() },
            Display { faces: FaceMode::Hidden, ..usual },
        ];
        let mut viewing = Self { eyes: vec![Eye::default()], layout: Layout::One(0), active: 0, ..self.clone() };
        viewing.places.views = true;
        let splits = [(0, Direction::Across), (0, Direction::Down), (1, Direction::Down)];
        for (beside, direction) in splits.into_iter().take(usize::from(count.saturating_sub(1))) {
            viewing.active = beside;
            viewing.split(direction);
        }
        viewing.active = 0;
        viewing.eyes.iter_mut().zip(displays).for_each(|(eye, display)| eye.display = display);
        viewing
    }

    /// Closes the view that was used last. The last one isn't closed but hidden.
    pub fn close(&mut self) {
        match self.layout.clone().without(self.active) {
            Some(layout) => {
                self.layout = layout;
                self.eyes.remove(self.active);
                self.active = 0;
            }
            None => self.places.views = false,
        }
    }

    /// Arranges the views and the page as somewhere else, and keeps everything else.
    pub fn arrange_like(&mut self, other: &Self) {
        let part = self.eye().part;
        self.eyes = other.eyes.iter().map(|eye| Eye { part, needs_fit: true, ..eye.clone() }).collect();
        (self.layout, self.places, self.shared, self.active) = (other.layout.clone(), other.places, other.shared, 0);
    }

    /// The widest lines, in pixels.
    pub const WIDEST: f32 = 50.0;

    /// The same with numbers that make sense, and with a single view unless each has exactly one place. For what comes
    /// from outside.
    #[must_use]
    pub(crate) fn repaired(mut self) -> Self {
        let mut shown: Vec<_> = self.layout.areas(Area::default()).iter().map(|(eye, _)| *eye).collect();
        shown.sort_unstable();
        if self.eyes.is_empty() || shown.len() > MOST_EYES || !shown.into_iter().eq(0..self.eyes.len()) {
            (self.eyes, self.layout) = (vec![Eye::default()], Layout::One(0));
        }
        self.active = self.active.min(self.eyes.len() - 1);
        (self.snap, self.rules) = (self.snap.repaired(), self.rules.repaired());
        self.handling.look = self.handling.look.repaired();
        self.line_width = self.line_width.clamp(0.0, Self::WIDEST);
        self.eyes.iter_mut().for_each(|eye| eye.display.grid_scale = eye.display.grid_scale.clamp(0.01, 1000.0));
        self.places = self.places.repaired();
        self
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use ldraw::Document;

    use super::*;
    use crate::Settings;

    #[test]
    fn new_views_are_like_the_one_that_was_used_last() {
        let (mut editor, ids) = opened(&["a.dat", "b.dat"]);
        editor.show(ids[1]);
        let mut viewing = Viewing::default();
        viewing.follow(&editor);
        viewing.arrange(ViewCount::Two);
        viewing.eyes[0].part = Some(ids[0]);
        viewing.enter(1);
        viewing.eyes[1].display.faces = FaceMode::RandomShapes;
        viewing.arrange(ViewCount::Four);
        let faces = |at: usize| (viewing.eyes[at].part, viewing.eyes[at].display.faces);
        assert_eq!([0, 2, 3].map(faces), [(Some(ids[1]), FaceMode::RandomShapes); 3]);
        assert_eq!((faces(1).0, viewing.active), (Some(ids[0]), 0));
    }

    fn opened(names: &[&str]) -> (Editor, Vec<PartId>) {
        let mut editor = Editor::new();
        let ids = names.iter().map(|name| editor.open(*name, None, Document::default())).collect();
        (editor, ids)
    }

    fn run(editor: &mut Editor, viewing: &mut Viewing, id: &str) {
        editor.run(viewing, id).unwrap();
    }

    /// proves: RND-043 RND-043a
    #[test]
    fn a_view_shows_every_open_part_as_it_did_the_last_time() {
        let (mut editor, ids) = opened(&["a", "b"]);
        let mut viewing = Viewing::default();
        viewing.follow(&editor);
        assert!(viewing.eye().needs_fit);
        run(&mut editor, &mut viewing, "view-left");
        run(&mut editor, &mut viewing, "zoom-in");
        run(&mut editor, &mut viewing, "show-axes");
        run(&mut editor, &mut viewing, "lock-direction");
        let before = viewing.eye().clone();
        editor.show(ids[0]);
        viewing.follow(&editor);
        assert_eq!((viewing.eye().part, viewing.eye().is_locked), (Some(ids[0]), false));
        run(&mut editor, &mut viewing, "view-back");
        editor.show(ids[1]);
        viewing.follow(&editor);
        let now = viewing.eye();
        assert_eq!((now.camera, now.is_locked, now.needs_fit), (before.camera, true, false));
        assert!(now.display.axes);
        editor.close(ids[1]);
        viewing.follow(&editor);
        assert_eq!(viewing.eye().camera.orientation, Viewpoint::Back.camera(1.0).orientation);
        assert_eq!(viewing.eye().seen.len(), 0, "closed parts are forgotten");
    }

    /// proves: INT-284 INT-284a
    #[test]
    fn a_view_can_stay_with_its_part() {
        let (mut editor, ids) = opened(&["a", "b"]);
        let mut viewing = Viewing::default();
        viewing.follow(&editor);
        run(&mut editor, &mut viewing, "split-beside");
        run(&mut editor, &mut viewing, "keep-part");
        let shown = |viewing: &Viewing| viewing.eyes.iter().map(|eye| eye.part).collect::<Vec<_>>();
        editor.show(ids[0]);
        viewing.follow(&editor);
        assert_eq!(shown(&viewing), [Some(ids[1]), Some(ids[0])]);
        // To work in the view that stays doesn't change what the other one shows.
        editor.show(viewing.enter(0).unwrap());
        viewing.follow(&editor);
        assert_eq!(shown(&viewing), [Some(ids[1]), Some(ids[0])]);
        viewing.enter(1);
        editor.show(ids[0]);
        run(&mut editor, &mut viewing, "keep-part");
        let new = editor.open("c", None, Document::default());
        viewing.follow(&editor);
        assert_eq!(shown(&viewing), [Some(new); 2], "if all stay, a new part is still seen");
        assert!(viewing.eyes.iter().all(|eye| eye.stays));
    }

    /// proves: WRK-097
    #[test]
    fn a_review_shows_a_part_in_up_to_four_ways() {
        let mut before = Viewing::default();
        before.places.views = false;
        let looks = |count: u8| {
            let viewing = before.for_review(count);
            assert!(viewing.places.views && viewing.layout.areas(Area::default()).len() == viewing.eyes.len());
            let displays = viewing.eyes.iter().map(|eye| &eye.display);
            displays.map(|display| (display.faces, display.lines, display.logos)).collect::<Vec<_>>()
        };
        let all = [
            (FaceMode::Own, LineStyle::AsSeen, true),
            (FaceMode::RandomShapes, LineStyle::AsSeen, false),
            (FaceMode::Own, LineStyle::Conditional, false),
            (FaceMode::Hidden, LineStyle::AsSeen, false),
        ];
        for count in 0..=5 {
            assert_eq!(looks(count), all[..usize::from(count.clamp(1, 4))]);
        }
    }

    /// proves: RND-046 RND-050 RND-053 RND-058
    #[test]
    fn keys_move_the_views_that_belong_together() {
        let (mut editor, _) = opened(&["a"]);
        let mut viewing = Viewing::default();
        viewing.follow(&editor);
        run(&mut editor, &mut viewing, "split-below");
        for id in ["share-position", "lock-direction", "pan-right", "zoom-in", "view-left", "view-corner"] {
            run(&mut editor, &mut viewing, id);
        }
        let [first, second] = &viewing.eyes[..] else { panic!("two views") };
        assert_eq!(first.camera.orientation, Eye::default().camera.orientation, "locked");
        let frame = Frame { camera: Camera { scale: USUAL_SCALE, ..first.camera }, area: Area::default() };
        assert!((frame.project(mesh::Vector::ZERO)[0] - 100.0).abs() < 1e-9);
        assert_eq!(first.camera.centre, second.camera.centre);
        assert_eq!(second.camera.scale, USUAL_SCALE, "the size isn't shared");
        for id in ["share-zoom", "zoom-in", "reset-view"] {
            run(&mut editor, &mut viewing, id);
        }
        for eye in &viewing.eyes {
            assert_eq!((eye.camera.centre, eye.camera.scale), (mesh::Vector::ZERO, USUAL_SCALE));
        }
    }

    /// proves: RND-043 INT-354
    #[test]
    fn what_was_arranged_is_there_the_next_time() {
        let (mut editor, _) = opened(&["a"]);
        let mut viewing = Viewing::default();
        for id in ["four-views-text-beside", "show-axes", "faces-sides", "share-zoom", "lock-direction", "more-text"] {
            run(&mut editor, &mut viewing, id);
        }
        viewing.layout.share(1, 0.25);
        let free = viewing.eyes[1].camera.orbited(10.0, 0.0);
        viewing.look(1, free);
        let mut settings = Settings { viewing: viewing.clone(), ..Settings::default() };
        settings.save_layout(&viewing);
        settings.save_layout(&viewing);
        let stored = serde_json::to_string(&settings).unwrap();
        let again: Settings = serde_json::from_str(&stored).unwrap();
        assert_eq!((&again.viewing.layout, again.viewing.places), (&viewing.layout, viewing.places));
        assert_eq!(again.viewing.eyes[0].display, viewing.eyes[0].display);
        assert!(again.viewing.shared.zoom && !again.viewing.eyes[0].is_locked);
        let from = |at: usize| Viewpoint::of(&again.viewing.eyes[at].camera);
        assert_eq!(from(1), Some(Viewpoint::FrontTopRight), "a free direction becomes a corner");
        assert_eq!([from(2), from(3)], [Some(Viewpoint::Top), Some(Viewpoint::Left)]);
        assert_eq!(again.layouts[1].name, "My layout 2");

        let wrong = stored.replace("{\"One\":3}", "{\"One\":77}");
        let repaired: Settings = serde_json::from_str(&wrong).unwrap();
        assert_eq!(repaired.viewing.layout, Layout::One(0), "a view that doesn't exist can't be shown");
        let unknown: Settings = serde_json::from_str("{\"viewing\":{\"eyes\":[]}}").unwrap();
        assert_eq!(unknown.viewing.eyes.len(), 1);
    }

    /// proves: INT-352 INT-353
    #[test]
    fn text_and_views_share_the_room() {
        let (mut editor, _) = opened(&["a"]);
        let mut viewing = Viewing::default();
        run(&mut editor, &mut viewing, "text-right");
        let usual = viewing.places.text_share;
        for (id, share) in [("more-text", 0.95), ("more-text", usual), ("more-views", 0.05), ("same-room", 0.5)] {
            run(&mut editor, &mut viewing, id);
            assert_eq!(viewing.places.text_share, share, "{id}");
        }
    }

    /// proves: RND-061
    #[test]
    fn the_last_view_leaves_a_place_to_open_it_again() {
        let (mut editor, _) = opened(&["a"]);
        let mut viewing = Viewing::default();
        run(&mut editor, &mut viewing, "two-views");
        run(&mut editor, &mut viewing, "close-view");
        assert_eq!((viewing.eyes.len(), viewing.places.views), (1, true));
        run(&mut editor, &mut viewing, "close-view");
        assert_eq!((viewing.eyes.len(), viewing.places.views), (1, false));
        run(&mut editor, &mut viewing, "open-views");
        assert!(viewing.places.views);
    }

    #[test]
    fn every_way_to_look_elsewhere_heeds_what_is_shared_and_locked() {
        let (mut editor, _) = opened(&["a.dat"]);
        let mut viewing = Viewing::default();
        viewing.follow(&editor);
        for id in ["split-beside", "share-position", "pan-right", "view-left"] {
            editor.run(&mut viewing, id).unwrap();
        }
        assert_eq!(viewing.eyes[0].camera.centre, viewing.eyes[1].camera.centre);
        editor.run(&mut viewing, "lock-direction").unwrap();
        let before = viewing.eye().camera.orientation;
        editor.run(&mut viewing, "face-picture").unwrap();
        assert_eq!(viewing.eye().camera.orientation, before);
    }

    #[test]
    fn stored_values_that_make_no_sense_become_possible_ones() {
        let stored = r#"{ "author": { "name": "Me" }, "viewing": {
            "line_width": 1e30, "aim": "Rainbows", "unit": "Studs",
            "layout": { "Split": { "direction": "Across", "share": 7.0, "halves": [{ "One": 0 }, { "One": 1 }] } },
            "eyes": [{ "camera": "Nowhere", "display": { "faces": "SomethingNewer", "points": true } }, {}],
            "places": { "text_share": -4.0, "text_size": 250, "text_side": "Behind" } } }"#;
        let Settings { viewing, author, .. } = serde_json::from_str(stored).unwrap();
        assert_eq!((author.name.as_str(), viewing.unit, viewing.aim), ("Me", Unit::Studs, Aim::default()));
        let areas = viewing.layout.areas(Area { width: 800.0, height: 600.0, ..Area::default() });
        assert!(areas.iter().all(|(_, area)| (80.0..=720.0).contains(&area.width)));
        assert_eq!(viewing.eyes[0].display, Display { points: true, ..Display::default() });
        assert_eq!((viewing.line_width, viewing.places.text_size), (Viewing::WIDEST, Places::LARGEST_TEXT));
        assert_eq!((viewing.places.text_share, viewing.places.text_side), (0.05, TextSide::Below));
    }

    #[test]
    fn what_was_begun_in_a_part_ends_with_it() {
        let (mut editor, ids) = opened(&["a.dat", "b.dat"]);
        let mut viewing = Viewing::default();
        viewing.follow(&editor);
        editor.run(&mut viewing, "measure-picture").unwrap();
        editor.run(&mut viewing, "add-triangle").unwrap();
        viewing.adding.as_mut().unwrap().points.push(ldraw::Point::ZERO);
        viewing.follow(&editor);
        assert!(viewing.measuring.is_some() && viewing.adding.as_ref().unwrap().has_begun());
        editor.show(ids[0]);
        viewing.follow(&editor);
        assert_eq!(viewing.measuring, None);
        assert!(!viewing.adding.unwrap().has_begun(), "it goes on without the points of the other part");
    }

    #[test]
    fn new_views_look_from_where_no_other_does() {
        for corner in [Viewpoint::FrontTopRight, Viewpoint::BackBottomLeft] {
            let mut viewing = Viewing { eyes: vec![Eye::from(corner)], ..Viewing::default() };
            viewing.arrange(ViewCount::Four);
            let names = viewing.eyes.iter().map(|eye| Viewpoint::of(&eye.camera).unwrap().name());
            assert_eq!(names.collect::<Vec<_>>(), ["Three quarters", "Front", "Top", "Left"]);
        }
    }
}
