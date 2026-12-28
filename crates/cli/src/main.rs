//! The part editor on the command line: the same commands as on the page, for files, scripts and agents.
#![allow(clippy::print_stdout, reason = "this is how it answers")]

mod disk;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use disk::Disk;
use editor::{Editor, FaceStyle, LineStyle, Stage, Store, Theme, Viewing, commands};
use ldraw::{Document, FileKey, Layer, Library, LineId, Palette, flatten_lines};
use serde_json::{Value, json};
use tools::Selection;
use viewport::{Area, Camera, Frame, Renderer, Shot};

const HELP: &str = "\
Usage:
  cli commands                             all commands and their settings, as JSON
  cli run COMMAND PART [NAME=VALUE]...     does something with a part and writes it back
  cli picture PART PICTURE.png             draws a part
Options:
  --library FOLDER   the LDraw library (else the folder in the variable LDRAWDIR)
  --font FILE        a font for the tool text; its name is that of the file without the ending
  --select LINES     what is selected before: 3,7-9 are lines, and 12#0 is the first shape that comes with line 12
  --out FILE         write the changed part here instead
  --size PIXELS      width and height of the picture (1024)
  --view YAW,PITCH   from where the part is seen, in degrees (30,25)
  --faces STYLE      how surfaces look: own, random, sides, marked-back, fronts, flatness, bulges, wireframe,
                     random-subparts or real (own)
  --lines STYLE      which edges are drawn: as-seen, all, edges, conditional, black or none (as-seen)
  --theme THEME      light or dark, for the background it is shown on (light)
  --toggle COMMANDS  commands that show or hide something, such as show-points,show-floor. Axes, rulers and numbers
                     are written over a view by the page and never in the picture";

type Failure = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match pollster::block_on(answer(&words)) {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("{}", json!({ "error": error.to_string() }));
            ExitCode::FAILURE
        }
    }
}

/// What was asked for: words and options.
struct Request<'a> {
    words: Vec<&'a str>,
    options: Vec<(&'a str, &'a str)>,
}

impl<'a> Request<'a> {
    fn read(given: &'a [String]) -> Result<Self, Failure> {
        let mut request = Self { words: Vec::new(), options: Vec::new() };
        let mut given = given.iter().map(String::as_str);
        while let Some(word) = given.next() {
            match word.strip_prefix("--") {
                Some(
                    name @ ("library" | "font" | "out" | "select" | "size" | "view" | "faces" | "lines" | "theme"
                    | "toggle"),
                ) => {
                    request.options.push((name, given.next().ok_or(format!("--{name} needs a value"))?));
                }
                Some(name) => return Err(format!("There is no option --{name}\n{HELP}").into()),
                None => request.words.push(word),
            }
        }
        Ok(request)
    }

    fn option(&self, name: &str) -> Option<&'a str> {
        self.options.iter().find(|(known, _)| *known == name).map(|(_, value)| *value)
    }
}

async fn answer(words: &[String]) -> Result<Value, Failure> {
    let request = Request::read(words)?;
    match &request.words[..] {
        ["commands"] => Ok(list()),
        ["run", command, part, settings @ ..] => run(&request, command, Path::new(part), settings).await,
        ["picture", part, picture] => draw(&request, Path::new(part), Path::new(picture)).await,
        _ => Err(HELP.into()),
    }
}

fn list() -> Value {
    let (editor, viewing) = (Editor::new(), Viewing::default());
    let settings = |command: &editor::Command| -> Value {
        let usual = command.usual_setup(&editor, &viewing);
        let field = |field: &tools::Field| {
            json!({ "name": field.id, "title": field.label, "help": field.help, "usual": usual.get(field.id),
                "values": match field.kind {
                    tools::Kind::Number { least, most, .. } => json!([least.to_string(), most.to_string()]),
                    tools::Kind::Whole { least, most } => json!([least, most]),
                    tools::Kind::Point(_) => json!("X Y Z"),
                    tools::Kind::Axes => json!("some of XYZ"),
                    tools::Kind::Frame => json!("where the origin is, then where x, y and z point to: 12 numbers"),
                    tools::Kind::Segment => json!("the two ends of a line: 6 numbers, or nothing"),
                    tools::Kind::Colour => json!("a colour code or 0x2RRGGBB"),
                    tools::Kind::Text => json!("text"),
                    tools::Kind::Font => json!("the name of a font"),
                    tools::Kind::Switch => json!(["false", "true"]),
                    tools::Kind::Choice(choices) => choices.iter().map(|choice| choice.id).collect(),
                } })
        };
        command.fields().iter().map(field).collect()
    };
    commands()
        .map(|command| {
            json!({ "command": command.id, "title": command.title, "formerly": command.formerly,
                "keys": command.keys, "settings": settings(&command) })
        })
        .collect()
}

/// The folders where files can be, with the names of what is in them.
struct Places(Vec<(Layer, Disk, Vec<String>)>);

impl Places {
    /// Brings files into the editor.
    async fn load(&self, editor: &mut Editor, wanted: BTreeSet<FileKey>) -> Result<(), Failure> {
        for file in wanted {
            let content = self.0.iter().filter(|(layer, ..)| *layer == file.layer).find_map(|(_, store, files)| {
                let path = files.iter().find(|path| FileKey::new(file.layer, path) == file)?;
                Some((store, path))
            });
            let Some((store, path)) = content else { return Err(format!("{} is gone", file.path).into()) };
            let content = store.read(path).await?;
            editor.update_library(|known| known.fill(file, &content));
        }
        Ok(())
    }
}

/// An editor with the part, all files it needs and what is to be selected.
async fn open(request: &Request<'_>, path: &Path) -> Result<(Editor, Places), Failure> {
    let folder = request.option("library").map(PathBuf::from).or_else(|| std::env::var_os("LDRAWDIR").map(Into::into));
    let library = Disk::new(folder.ok_or("Say where the library is: --library FOLDER")?);
    let beside = Disk::new(path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new(".")));
    let name = path.file_name().ok_or("Name a part file")?.to_string_lossy();
    let document = Document::read(&beside.read(&name).await?);

    let mut editor = Editor::new();
    editor.set_palette(Palette::read(&String::from_utf8_lossy(&library.read("LDConfig.ldr").await?)));
    let is_used = |path: &&String| [".dat", ".png"].iter().any(|end| path.to_ascii_lowercase().ends_with(end));
    let (all, own) = (library.list().await?, beside.top().await?);
    let places = Places(vec![(Layer::Official, library, all), (Layer::Beside, beside, own)]);
    editor.update_library(|known| {
        for (layer, _, files) in &places.0 {
            files.iter().filter(is_used).for_each(|file| known.list(FileKey::new(*layer, file)));
        }
    });
    loop {
        let wanted = editor.library().wanted_by(&document);
        if wanted.is_empty() {
            break;
        }
        places.load(&mut editor, wanted).await?;
    }
    let selection = request.option("select").map(|lines| {
        read_selection(&document, editor.library(), lines).ok_or("--select needs lines of the part, like 3,7-9,12#0")
    });
    editor.open(name, None, document);
    if let Some(selection) = selection {
        editor.select(selection?)?;
    }
    Ok((editor, places))
}

async fn run(request: &Request<'_>, command: &str, path: &Path, settings: &[&str]) -> Result<Value, Failure> {
    let (mut editor, _) = open(request, path).await?;
    let value = |setting: &&str| {
        let (name, value) = setting.split_once('=').ok_or(format!("{setting} is not NAME=VALUE"))?;
        Ok::<_, String>((name.to_owned(), value.to_owned()))
    };
    let values = settings.iter().map(value).collect::<Result<_, _>>()?;
    if let Some(font) = request.option("font").map(Path::new) {
        let folder = Disk::new(font.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new(".")));
        let file = font.file_name().ok_or("Name a font file")?.to_string_lossy();
        let name = font.file_stem().unwrap_or_default().to_string_lossy();
        editor.add_font(&name, folder.read(&file).await?)?;
    }
    let done = editor.run_with(&mut Viewing::default(), command, &values)?;
    let mut output = tools::Output::default();
    if let Some(job) = editor.job() {
        editor.answer(job.run(&|_| {}))?;
        output = editor.apply_tool()?.output;
    }
    let counts: Vec<_> = output.counts.iter().map(ToString::to_string).collect();
    let part = editor.part().ok_or("The part is gone")?;
    let out = request.option("out").map_or(path, Path::new);
    if part.is_changed() || out != path {
        let folder = out.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let name = out.file_name().ok_or("Name a file for --out")?.to_string_lossy();
        Disk::new(folder).write(&name, &part.document().write()).await?;
    }
    let points: Vec<_> = part.selection().points.values().map(tools::SettingValue::write).collect();
    Ok(
        json!({ "changed": part.is_changed(), "message": done.message, "result": counts, "text": output.text, "file": output.file,
        "selected": { "lines": write_selection(part.document(), part.selection()), "points": points } }),
    )
}

/// The lines, and single shapes that come with them, that something like `3,7-9,12#0` means. Nothing if the part doesn't
/// have them all.
fn read_selection(document: &Document, library: &Library, text: &str) -> Option<Selection> {
    let position = |number: &str| number.parse::<usize>().ok()?.checked_sub(1);
    let mut selection = Selection::default();
    for word in text.split(',') {
        let mut next = Selection::default();
        if let Some((number, place)) = word.split_once('#') {
            let line = document.line_at(position(number)?)?.id();
            let place = Some(place.parse().ok()?);
            let shapes = flatten_lines(document, None, library, &|other| other == line).shapes;
            next.inside.insert((line, shapes.iter().find(|placed| placed.inside == place)?.inside?));
        } else {
            let (first, last) = word.split_once('-').unwrap_or((word, word));
            let (first, last) = (position(first)?, position(last)?);
            next.lines = (first..=last).map(|at| Some(document.line_at(at)?.id())).collect::<Option<_>>()?;
            next.lines.first()?;
        }
        selection.add(next);
    }
    Some(selection)
}

/// Selected lines and shapes, as [`read_selection`] reads them.
fn write_selection(document: &Document, selection: &Selection) -> String {
    let number = |line: &LineId| document.position(*line).map(|at| at + 1);
    let mut lines: Vec<usize> = selection.lines.iter().filter_map(number).collect();
    lines.sort_unstable();
    let ranges = lines.chunk_by(|a, b| a + 1 == *b).map(|range| match range {
        [first, .., last] => format!("{first}-{last}"),
        _ => range.iter().map(ToString::to_string).collect(),
    });
    let inside = selection.inside.iter().filter_map(|(line, place)| Some(format!("{}#{place}", number(line)?)));
    ranges.chain(inside).collect::<Vec<_>>().join(",")
}

async fn draw(request: &Request<'_>, path: &Path, picture: &Path) -> Result<Value, Failure> {
    let (mut editor, places) = open(request, path).await?;
    let pixels: u32 = request.option("size").unwrap_or("1024").parse()?;
    let size = f64::from(pixels);
    let (yaw, pitch) = request.option("view").unwrap_or("30,25").split_once(',').ok_or("--view needs YAW,PITCH")?;
    let mut stage = Stage::default();
    let mut viewing = Viewing::default();
    let display = &mut viewing.eye_mut().display;
    if let Some(name) = request.option("faces") {
        display.faces = style(&FaceStyle::ALL, "faces", name)?;
    }
    if let Some(name) = request.option("lines") {
        display.lines = style(&LineStyle::ALL, "lines", name)?;
    }
    let theme = match request.option("theme") {
        None | Some("light") => Theme::LIGHT,
        Some("dark") => Theme::DARK,
        Some(other) => return Err(format!("There is no theme {other}").into()),
    };
    for command in request.option("toggle").into_iter().flat_map(|commands| commands.split(',')) {
        editor.run(&mut viewing, command)?;
    }
    loop {
        let missing = stage.refresh(&editor, &viewing);
        if missing.is_empty() {
            break;
        }
        places.load(&mut editor, missing).await?;
    }
    let camera = stage.fitting(Camera::turned(yaw.parse()?, pitch.parse()?), size, size);
    let area = Area { width: size, height: size, ..Area::default() };
    let view = stage.view(Frame { camera, area }, viewing.active, &viewing, &theme);
    let shot = Shot { scene: stage.scene(), view: &view };
    let drawn = Renderer::new().await?.picture([pixels; 2], &[shot]).await;
    let drawn = drawn.ok_or_else(|| format!("The graphics chip can't make a picture of {pixels} pixels"))?;

    let mut encoder = png::Encoder::new(std::fs::File::create(picture)?, drawn.width, drawn.height);
    encoder.set_color(png::ColorType::Rgba);
    let pixels: Vec<u8> = drawn.straight().collect();
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(json!({ "picture": picture, "width": drawn.width, "height": drawn.height }))
}

/// The style whose command ends with a name.
fn style<T: Copy>(all: &[(T, &str)], kind: &str, name: &str) -> Result<T, Failure> {
    let known = all.iter().find(|(_, command)| command.strip_prefix(kind).is_some_and(|end| end[1..] == *name));
    known.map(|(style, _)| *style).ok_or_else(|| format!("There is no --{kind} {name}\n{HELP}").into())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use super::*;

    #[test]
    fn a_selection_is_read_only_if_the_part_has_all_of_it() {
        let mut library = Library::default();
        library.insert(FileKey::new(Layer::Beside, "two.dat"), Document::parse("2 24 0 0 0 1 0 0\n2 24 0 0 0 2 0 0"));
        let line = "2 24 0 0 0 1 0 0";
        let document = Document::parse(&format!("{line}\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 two.dat\n{line}"));
        let read = |text: &str| Some(write_selection(&document, &read_selection(&document, &library, text)?));
        for (text, same) in [("3", "3"), ("1-3", "1-3"), ("2#1,1", "1,2#1"), ("2,2#0", "2"), ("2#0,1-2", "1-2")] {
            assert_eq!(read(text).as_deref(), Some(same), "{text}");
        }
        for text in ["", "0", "4", "3-1", "1-4", "1-99999999999", "2#2", "1#0", "a", "1,"] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
