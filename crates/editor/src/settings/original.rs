//! Reads the file `settings.gz` of the original program: objects as Java writes them, compressed with GZIP.

use std::rc::Rc;

use ldraw::Colour;
use tools::SettingValue;

use super::{Appearance, OwnColours, Preference, Settings};
use crate::{commands, inflate};

/// No settings are larger than this.
const LARGEST: usize = 64 << 20;
/// How deep values may be inside of others.
const DEEPEST: usize = 64;

/// The settings that both programs have. Nothing if the file isn't one of the original.
pub fn read(file: &[u8]) -> Option<Settings> {
    let stream = unzip(file)?;
    let mut reader = Reader { rest: stream.strip_prefix(b"\xAC\xED\x00\x05")?, known: Vec::new(), depth: 0 };
    // The states of the windows come first. Every version of the settings had a user name.
    let state = std::iter::from_fn(|| reader.value()).take(8).find(|state| state.field("ldrawUserName").is_some())?;
    let mut settings = Settings { is_set_up: true, ..Settings::default() };
    let text = |name: &str| match state.field(name)? {
        Value::Text(text) => Some(text.trim().to_owned()),
        _ => None,
    };
    let number = |name: &str| match state.field(name)? {
        Value::Number(number) => Some(*number),
        _ => None,
    };
    let whole = |name: &str| number(name).map(|number| number.round().clamp(-1.0, 255.0));
    let switch = |name: &str, off: &str| number(name).map(|on| ((on != 0.0) != (off == "off")).to_string());
    let theme = text("theming").map(|name| name.to_lowercase()).filter(|name| name != "default");
    let values = [
        ("name", text("realUserName")),
        ("user", text("ldrawUserName")),
        ("licence", text("license").filter(|line| !line.is_empty())),
        ("theme", theme.or_else(|| Some(Appearance::System.write()))),
        ("icons", whole("iconSize").map(|size| if size < 0.0 { 12.0 } else { 16.0 + 4.0 * size }.to_string())),
        (
            "sharpness",
            number("viewportScaleFactor").map(|factor| if factor < 0.001 { 1.0 } else { factor }.to_string()),
        ),
        ("autosave", whole("autosaveIntervalInMinutes").map(|minutes| minutes.to_string())),
        ("pasted-free", switch("disableMAD3D", "off")),
        ("pasted-text-free", switch("disableMADtext", "off")),
        ("live-subfiles", state.field("syncWithLpeInline").and_then(|value| value.field("value")).map(Value::is_true)),
        ("keep-reviews", switch("partReviewStoreLocalFiles", "off")),
        (
            "review-views",
            whole("partReview3dViewCount").map(|views| if views <= 0.0 { 4.0 } else { views }.to_string()),
        ),
    ];
    for (name, value) in values {
        if let (Some(value), Ok(preference)) = (value, Preference::named(name))
            && let Err(error) = preference.write(&mut settings, &value)
        {
            tracing::debug!(%error, "a setting of the original doesn't fit");
        }
    }
    let palette = state.field("userPalette").map(|palette| palette.items().filter_map(colour).collect::<Vec<_>>());
    if let Some(palette) = palette.filter(|palette| !palette.is_empty()) {
        settings.palette = OwnColours(palette);
    }
    for (keys, tasks) in [("key3DStrings", "key3DTasks"), ("keyTextStrings", "keyTextTasks")] {
        let (Some(keys), Some(tasks)) = (state.field(keys), state.field(tasks)) else { continue };
        for (key, task) in keys.items().zip(tasks.items()) {
            if let (Value::Text(key), Value::Text(task)) = (&**key, &**task) {
                take_key(&mut settings, key, task);
            }
        }
    }
    Some(settings)
}

fn colour(value: &Rc<Value>) -> Option<Colour> {
    let number = |name: &str| match value.field(name)? {
        Value::Number(number) => Some(*number),
        _ => None,
    };
    let code = number("colourNumber")?;
    let channel = |name: &str| Some((number(name)? * 255.0).round() as u8);
    if code >= 0.0 {
        return Some(Colour::Code(code as u32));
    }
    Some(Colour::Direct([channel("r")?, channel("g")?, channel("b")?]))
}

/// Finds the command that does the same as a task of the original, by its name.
fn take_key(settings: &mut Settings, key: &str, task: &str) {
    let words = |text: &str| text.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " ");
    let task = words(task.strip_prefix("EDITORTEXT_").unwrap_or(task));
    let same = |name: &str| words(name).split_whitespace().eq(task.split_whitespace());
    let command = commands()
        .find(|command| same(command.id) || same(command.title) || command.formerly.iter().any(|name| same(name)));
    let Some(command) = command else { return };
    let mut keys: Vec<&str> = key.split('+').map(str::trim).filter(|key| !key.is_empty()).collect();
    let Some(last) = keys.pop() else { return };
    let mut keys: Vec<&str> =
        keys.into_iter().map(|key| if matches!(key, "Cmd" | "Command") { "Ctrl" } else { key }).collect();
    keys.sort_unstable_by_key(|key| ["Ctrl", "Alt", "Shift"].iter().position(|known| known.eq_ignore_ascii_case(key)));
    let last = match last.to_uppercase().strip_prefix("NUMPAD_").or_else(|| last.strip_prefix("Keypad_")) {
        Some(digit) => format!("Num{digit}"),
        None if last.chars().count() == 1 => last.to_uppercase(),
        None => last.to_owned(),
    };
    let key = keys.into_iter().map(str::to_owned).chain([last]).collect::<Vec<_>>().join("+");
    if !command.keys.contains(&&*key) {
        settings.keys.insert(command.id.to_owned(), vec![key]);
    }
}

fn unzip(file: &[u8]) -> Option<Vec<u8>> {
    let head = file.get(..10).filter(|head| head.starts_with(b"\x1F\x8B\x08"))?;
    // Java writes no name and no comment.
    if head[3] != 0 {
        return None;
    }
    inflate(&file[10..], LARGEST)
}

/// Something a Java program wrote.
#[derive(Debug)]
enum Value {
    /// Nothing, or something that no setting needs.
    None,
    Number(f64),
    /// Also the name of a value of an `enum`.
    Text(String),
    List(Vec<Rc<Value>>),
    /// The fields of an object, and what its class wrote by itself.
    Object(Vec<(String, Rc<Value>)>, Vec<Rc<Value>>),
}

impl Value {
    fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(fields, _) => fields.iter().find(|(known, _)| known == name).map(|(_, value)| &**value),
            _ => None,
        }
    }

    fn items(&self) -> impl Iterator<Item = &Rc<Self>> {
        match self {
            Self::List(items) | Self::Object(_, items) => items.iter(),
            _ => [].iter(),
        }
    }

    fn is_true(&self) -> String {
        matches!(self, Self::Number(number) if *number != 0.0).to_string()
    }
}

/// How the objects of a class are written.
#[derive(Debug)]
struct Class {
    name: String,
    flags: u8,
    /// The type and the name of each field.
    fields: Vec<(u8, String)>,
    parent: Option<Rc<Class>>,
}

/// Something a stream can refer to later.
#[derive(Clone, Debug)]
enum Known {
    Class(Rc<Class>),
    Value(Rc<Value>),
}

struct Reader<'a> {
    rest: &'a [u8],
    known: Vec<Known>,
    depth: usize,
}

impl Reader<'_> {
    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (bytes, rest) = self.rest.split_first_chunk::<N>()?;
        self.rest = rest;
        Some(*bytes)
    }

    fn skip(&mut self, count: usize) -> Option<()> {
        self.rest = self.rest.get(count..)?;
        Some(())
    }

    fn string(&mut self) -> Option<String> {
        let length = usize::from(u16::from_be_bytes(self.bytes()?));
        let (text, rest) = self.rest.split_at_checked(length)?;
        self.rest = rest;
        Some(String::from_utf8_lossy(text).into_owned())
    }

    fn reference(&mut self) -> Option<Known> {
        let at = u32::from_be_bytes(self.bytes()?).checked_sub(0x7E_0000)?;
        self.known.get(at as usize).cloned()
    }

    /// Something that is no plain number, and what kind of entry it was.
    fn value(&mut self) -> Option<Rc<Value>> {
        self.depth += 1;
        let value = if self.depth > DEEPEST { None } else { self.entry() };
        self.depth -= 1;
        value
    }

    fn entry(&mut self) -> Option<Rc<Value>> {
        let [kind] = self.bytes()?;
        match kind {
            0x70 => Some(Rc::new(Value::None)),
            0x71 => match self.reference()? {
                Known::Value(value) => Some(value),
                Known::Class(_) => None,
            },
            0x73 => {
                let class = self.class()??;
                let at = self.reserve();
                let (mut fields, mut extra) = (Vec::new(), Vec::new());
                self.object(&class, &mut fields, &mut extra)?;
                Some(self.keep(at, Value::Object(fields, extra)))
            }
            0x74 => {
                let at = self.reserve();
                let text = self.string()?;
                Some(self.keep(at, Value::Text(text)))
            }
            0x75 => {
                let class = self.class()??;
                let at = self.reserve();
                let count = u32::from_be_bytes(self.bytes()?);
                let kind = *class.name.as_bytes().get(1)?;
                let items = (0..count).map(|_| self.field(kind)).collect::<Option<_>>()?;
                Some(self.keep(at, Value::List(items)))
            }
            0x7E => {
                self.class()??;
                let at = self.reserve();
                let name = self.value()?;
                self.known[at] = Known::Value(Rc::clone(&name));
                Some(name)
            }
            _ => None,
        }
    }

    fn reserve(&mut self) -> usize {
        self.known.push(Known::Value(Rc::new(Value::None)));
        self.known.len() - 1
    }

    fn keep(&mut self, at: usize, value: Value) -> Rc<Value> {
        let value = Rc::new(value);
        self.known[at] = Known::Value(Rc::clone(&value));
        value
    }

    /// The outer answer says whether it can be read, the inner one whether there is a class.
    fn class(&mut self) -> Option<Option<Rc<Class>>> {
        let [kind] = self.bytes()?;
        match kind {
            0x70 => Some(None),
            0x71 => match self.reference()? {
                Known::Class(class) => Some(Some(class)),
                Known::Value(_) => None,
            },
            0x72 => {
                let name = self.string()?;
                self.skip(8)?;
                let at = self.reserve();
                let [flags] = self.bytes()?;
                let mut fields = Vec::new();
                for _ in 0..u16::from_be_bytes(self.bytes()?) {
                    let [kind] = self.bytes()?;
                    fields.push((kind, self.string()?));
                    if matches!(kind, b'L' | b'[') {
                        self.value()?;
                    }
                }
                self.extra(&mut Vec::new())?;
                self.depth += 1;
                let parent = if self.depth > DEEPEST { None } else { self.class()? };
                self.depth -= 1;
                let class = Rc::new(Class { name, flags, fields, parent });
                self.known[at] = Known::Class(Rc::clone(&class));
                Some(Some(class))
            }
            _ => None,
        }
    }

    /// The fields of a class and before them those of the classes it extends.
    fn object(
        &mut self,
        class: &Class,
        fields: &mut Vec<(String, Rc<Value>)>,
        extra: &mut Vec<Rc<Value>>,
    ) -> Option<()> {
        if let Some(parent) = &class.parent {
            self.object(parent, fields, extra)?;
        }
        // Classes that write everything by themselves can't be read without knowing them.
        if class.flags & 2 == 0 {
            return None;
        }
        for (kind, name) in &class.fields {
            fields.push((name.clone(), self.field(*kind)?));
        }
        if class.flags & 1 != 0 { self.extra(extra) } else { Some(()) }
    }

    fn field(&mut self, kind: u8) -> Option<Rc<Value>> {
        let number = match kind {
            b'B' => f64::from(i8::from_be_bytes(self.bytes()?)),
            b'Z' => f64::from(self.bytes::<1>()?[0]),
            b'C' => f64::from(u16::from_be_bytes(self.bytes()?)),
            b'S' => f64::from(i16::from_be_bytes(self.bytes()?)),
            b'I' => f64::from(i32::from_be_bytes(self.bytes()?)),
            b'J' => i64::from_be_bytes(self.bytes()?) as f64,
            b'F' => f64::from(f32::from_be_bytes(self.bytes()?)),
            b'D' => f64::from_be_bytes(self.bytes()?),
            b'L' | b'[' => return self.value(),
            _ => return None,
        };
        Some(Rc::new(Value::Number(number)))
    }

    /// What a class wrote by itself: bytes, which only the class understands, and values.
    fn extra(&mut self, values: &mut Vec<Rc<Value>>) -> Option<()> {
        loop {
            match *self.rest.first()? {
                0x77 => {
                    let [_, length] = self.bytes()?;
                    self.skip(length.into())?;
                }
                0x78 => return self.skip(1),
                0x7A => {
                    self.skip(1)?;
                    let length = u32::from_be_bytes(self.bytes()?);
                    self.skip(length as usize)?;
                }
                _ => values.push(self.value()?),
            }
        }
    }
}
