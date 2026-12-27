//! The part editor on the command line: the same commands as on the page, for files, scripts and agents.
#![allow(clippy::print_stdout, reason = "this is how it answers")]

mod disk;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use disk::Disk;
use editor::{Editor, FaceStyle, Stage, Store, Theme, Viewing, commands};
use ldraw::{Document, FileKey, Layer, LineId, Palette};
use serde_json::{Value, json};
use tools::Selection;
use viewport::{Area, Camera, Frame, Renderer};

const HELP: &str = "\
Usage:
  cli commands                             all commands and their settings, as JSON
  cli run COMMAND PART [NAME=VALUE]...     does something with a part and writes it back
  cli picture PART PICTURE.png             draws a part
Options:
  --library FOLDER   the LDraw library (else the folder in the variable LDRAWDIR)
  --select LINES     what is selected before: 3,7-9 are lines, and 12#0 is the first shape that comes with line 12
  --out FILE         write the changed part here instead
  --size PIXELS      width and height of the picture (1024)
  --view YAW,PITCH   from where the part is seen, in degrees (30,25)
  --wireframe        only edges and borders of surfaces";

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
                Some("wireframe") => request.options.push(("wireframe", "")),
                Some(name @ ("library" | "out" | "select" | "size" | "view")) => {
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
                    tools::Kind::Point => json!("X Y Z"),
                    tools::Kind::Axes => json!("some of XYZ"),
                    tools::Kind::Frame => json!("where the origin is, then where x, y and z point to: 12 numbers"),
                    tools::Kind::Colour => json!("a colour code or 0x2RRGGBB"),
                    tools::Kind::Text => json!("text"),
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

/// An editor with the part and all files it needs.
async fn open(request: &Request<'_>, path: &Path) -> Result<Editor, Failure> {
    let folder = request.option("library").map(PathBuf::from).or_else(|| std::env::var_os("LDRAWDIR").map(Into::into));
    let library = Disk::new(folder.ok_or("Say where the library is: --library FOLDER")?);
    let beside = Disk::new(path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new(".")));
    let name = path.file_name().ok_or("Name a part file")?.to_string_lossy();
    let document = Document::read(&beside.read(&name).await?);

    let mut editor = Editor::new();
    editor.set_palette(Palette::read(&String::from_utf8_lossy(&library.read("LDConfig.ldr").await?)));
    let is_part = |path: &&String| path.to_ascii_lowercase().ends_with(".dat");
    let places = [(Layer::Official, &library, library.list().await?), (Layer::Beside, &beside, beside.top().await?)];
    editor.update_library(|known| {
        for (layer, _, files) in &places {
            files.iter().filter(is_part).for_each(|file| known.list(FileKey::new(*layer, file)));
        }
    });
    loop {
        let wanted = editor.library().wanted_by(&document);
        if wanted.is_empty() {
            break;
        }
        for file in wanted {
            let content = places.iter().filter(|(layer, ..)| *layer == file.layer).find_map(|(_, store, files)| {
                let path = files.iter().find(|path| FileKey::new(file.layer, path) == file)?;
                Some((store, path))
            });
            let Some((store, path)) = content else { return Err(format!("{} is gone", file.path).into()) };
            let content = Document::read(&store.read(path).await?);
            editor.update_library(|known| known.insert(file, content));
        }
    }
    editor.open(name, None, document);
    Ok(editor)
}

async fn run(request: &Request<'_>, command: &str, path: &Path, settings: &[&str]) -> Result<Value, Failure> {
    let mut editor = open(request, path).await?;
    let value = |setting: &&str| {
        let (name, value) = setting.split_once('=').ok_or(format!("{setting} is not NAME=VALUE"))?;
        Ok::<_, String>((name.to_owned(), value.to_owned()))
    };
    let values = settings.iter().map(value).collect::<Result<_, _>>()?;
    if let Some(lines) = request.option("select") {
        let part = editor.part().ok_or("The part is gone")?;
        editor.select(marked(part.document(), lines).ok_or("--select needs lines of the part, like 3,7-9,12#0")?)?;
    }
    let done = editor.run_with(&mut Viewing::default(), command, &values)?;
    let mut counts = Vec::new();
    if let Some(job) = editor.job() {
        editor.answer(job.run(&|_| {}))?;
        counts = editor.apply_tool()?.output.counts.iter().map(ToString::to_string).collect();
    }
    let part = editor.part().ok_or("The part is gone")?;
    let out = request.option("out").map_or(path, Path::new);
    if part.is_changed() || out != path {
        let folder = out.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let name = out.file_name().ok_or("Name a file for --out")?.to_string_lossy();
        Disk::new(folder).write(&name, &part.document().write()).await?;
    }
    let points: Vec<_> = part.selection().points.values().map(tools::SettingValue::write).collect();
    Ok(json!({ "changed": part.is_changed(), "message": done.message, "result": counts,
        "selected": { "lines": mark(part.document(), part.selection()), "points": points } }))
}

/// The lines, and single shapes that come with them, that something like `3,7-9,12#0` means.
fn marked(document: &Document, text: &str) -> Option<Selection> {
    let mut selection = Selection::default();
    let line = |number: &str| Some(document.line_at(number.parse::<usize>().ok()?.checked_sub(1)?)?.id());
    for word in text.split(',') {
        if let Some((number, place)) = word.split_once('#') {
            selection.inside.insert((line(number)?, place.parse().ok()?));
        } else {
            let (first, last) = word.split_once('-').unwrap_or((word, word));
            let [first, last] = [first, last].map(|number| document.position(line(number)?));
            selection.lines.extend((first?..=last?).filter_map(|at| Some(document.line_at(at)?.id())));
        }
    }
    Some(selection)
}

/// Selected lines and shapes, as [`marked`] reads them.
fn mark(document: &Document, selection: &Selection) -> String {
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
    let editor = open(request, path).await?;
    let size: f64 = request.option("size").unwrap_or("1024").parse()?;
    let (yaw, pitch) = request.option("view").unwrap_or("30,25").split_once(',').ok_or("--view needs YAW,PITCH")?;
    let mut stage = Stage::default();
    let mut viewing = Viewing::default();
    if request.option("wireframe").is_some() {
        viewing.eye_mut().display.faces = FaceStyle::Wireframe;
    }
    stage.refresh(&editor, &viewing);
    let camera = stage.fitting(Camera::turned(yaw.parse()?, pitch.parse()?), size, size);
    let area = Area { width: size, height: size, ..Area::default() };
    let view = stage.view(Frame { camera, area }, &viewing.eye().display, &viewing, &Theme::LIGHT);
    let drawn = Renderer::new().await?.picture(stage.scene(), &view).await.ok_or("The graphics chip went away")?;

    let mut encoder = png::Encoder::new(std::fs::File::create(picture)?, drawn.width, drawn.height);
    encoder.set_color(png::ColorType::Rgba);
    let pixels: Vec<u8> = drawn.straight().collect();
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(json!({ "picture": picture, "width": drawn.width, "height": drawn.height }))
}
