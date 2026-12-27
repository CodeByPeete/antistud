//! The part editor on the command line: the same commands as on the page, for files, scripts and agents.

mod desk;
mod disk;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use desk::{Desk, split};
use disk::Disk;
use editor::{Editor, FaceStyle, Stage, Store, Theme, Viewing, commands};
use ldraw::IssueKind;
use serde_json::{Value, json};
use viewport::{Area, Camera, Frame, Renderer};

const HELP: &str = "\
Usage:
  cli commands                             all commands and their settings, as JSON
  cli run COMMAND PART [NAME=VALUE]...     does something with a part and writes it back
  cli check PATH...                        what is wrong with parts, or with all parts in folders
  cli fix PART [KIND]...                   repairs these kinds of problems, or all that need no decision
  cli picture PART PICTURE.png             draws a part
Options:
  --library FOLDER   the LDraw library (else the folder in the variable LDRAWDIR)
  --out FILE         write the changed part here instead
  --size PIXELS      width and height of the picture (1024)
  --view YAW,PITCH   from where the part is seen, in degrees (30,25)
  --wireframe        only edges and borders of surfaces";

/// Pixels that a picture can be wide and high; every graphics chip can draw these.
const SIZES: std::ops::RangeInclusive<f64> = 1.0..=8192.0;

type Failure = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned()).collect();
    let (answer, code) = match pollster::block_on(answer(&words)) {
        Ok(answer) => (answer, ExitCode::SUCCESS),
        Err(error) => (json!({ "error": error.to_string() }), ExitCode::FAILURE),
    };
    // Whoever asked may have stopped listening.
    writeln!(std::io::stdout(), "{answer}").map_or(ExitCode::FAILURE, |()| code)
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
                Some(name @ ("library" | "out" | "size" | "view")) => {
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
        ["check", first, rest @ ..] => check(&request, &[&[*first], rest].concat()).await,
        ["fix", part, kinds @ ..] => fix(&request, Path::new(part), kinds).await,
        ["picture", part, picture] => draw(&request, Path::new(part), Path::new(picture)).await,
        _ => Err(HELP.into()),
    }
}

fn list() -> Value {
    let settings = |id: &str| match tools::Tool::named(id) {
        Some(tool) => {
            let usual = tool.usual_setup();
            let field = |field: &tools::Field| {
                json!({ "name": field.id, "title": field.label, "help": field.help, "usual": usual[field.id],
                    "values": match field.kind {
                        tools::Kind::Number { least, most, .. } => json!([least.to_string(), most.to_string()]),
                        tools::Kind::Switch => json!(["false", "true"]),
                        tools::Kind::Choice(choices) => choices.iter().map(|choice| choice.id).collect(),
                    } })
            };
            tool.fields.iter().map(field).collect()
        }
        None => Vec::new(),
    };
    commands()
        .map(|command| {
            json!({ "command": command.id, "title": command.title, "formerly": command.formerly,
                "keys": command.keys, "settings": settings(command.id) })
        })
        .collect()
}

/// An editor with the part and all files it needs.
async fn open(request: &Request<'_>, path: &Path) -> Result<Editor, Failure> {
    let mut desk = Desk::new(request).await?;
    desk.open(path).await?;
    Ok(desk.editor)
}

/// All parts at some places, by folder. Folders that are only linked have to be named themselves.
fn parts_at(paths: &[&str]) -> Result<BTreeSet<PathBuf>, Failure> {
    let mut found = BTreeSet::new();
    let mut open: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    while let Some(path) = open.pop() {
        if !path.is_dir() {
            found.insert(path);
            continue;
        }
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let path = entry.path();
            // Links to folders may lead in circles.
            let is_part = || path.extension().is_some_and(|end| end.eq_ignore_ascii_case("dat")) && !path.is_dir();
            if entry.file_type()?.is_dir() || is_part() {
                open.push(path);
            }
        }
    }
    Ok(found)
}

/// What is wrong with parts.
async fn check(request: &Request<'_>, paths: &[&str]) -> Result<Value, Failure> {
    let mut desk = Desk::new(request).await?;
    let mut problems = Vec::new();
    let paths = parts_at(paths)?;
    for path in &paths {
        desk.open(path).await?;
        let Some(part) = desk.editor.part() else { continue };
        problems.extend(desk.editor.issues().iter().map(|issue| {
            json!({ "file": path, "line": issue.line.and_then(|line| part.document().position(line)).map(|at| at + 1),
                "severity": issue.kind.severity(), "kind": issue.kind, "problem": issue.words(part.document()),
                "fix": issue.kind.repair().words() })
        }));
        let id = part.id();
        desk.editor.close(id);
    }
    Ok(json!({ "parts": paths.len(), "problems": problems }))
}

/// Repairs some kinds of problems of a part, or all that need no decision.
async fn fix(request: &Request<'_>, path: &Path, kinds: &[&str]) -> Result<Value, Failure> {
    if kinds.is_empty() {
        return run(request, "fix-all", path, &[]).await;
    }
    let known =
        |kind: &&str| serde_json::from_value(json!(kind)).map_err(|_| format!("There is no kind of problem {kind}"));
    let kinds: Vec<IssueKind> = kinds.iter().map(known).collect::<Result<_, _>>()?;
    let mut editor = open(request, path).await?;
    let mut issues = editor.issues().to_vec();
    issues.retain(|issue| kinds.contains(&issue.kind));
    let fixed = editor.fix(&issues)?;
    let changed = save(request, path, &editor).await?;
    Ok(json!({ "changed": changed, "fixed": fixed, "left": editor.issues().len() }))
}

/// Writes the changed part back, or where `--out` says. Says whether it is changed.
async fn save(request: &Request<'_>, path: &Path, editor: &Editor) -> Result<bool, Failure> {
    let part = editor.part().ok_or("The part is gone")?;
    let out = request.option("out").map_or(path, Path::new);
    if part.is_changed() || out != path {
        let (folder, name) = split(out)?;
        Disk::new(folder).write(&name, &part.document().write()).await?;
    }
    Ok(part.is_changed())
}

async fn run(request: &Request<'_>, command: &str, path: &Path, settings: &[&str]) -> Result<Value, Failure> {
    let mut editor = open(request, path).await?;
    let done = editor.run(&mut Viewing::default(), command)?;
    if !settings.is_empty() && editor.part().is_none_or(|part| part.trial().is_none()) {
        return Err(format!("{command} has no settings").into());
    }
    for setting in settings {
        let (name, value) = setting.split_once('=').ok_or(format!("{setting} is not NAME=VALUE"))?;
        editor.set(name, value)?;
    }
    let mut counts = Vec::new();
    if let Some(job) = editor.job() {
        editor.answer(job.run(&|_| {}))?;
        counts = editor.apply_tool()?.output.counts.iter().map(ToString::to_string).collect();
    }
    let changed = save(request, path, &editor).await?;
    Ok(json!({ "changed": changed, "message": done.message, "result": counts }))
}

async fn draw(request: &Request<'_>, path: &Path, picture: &Path) -> Result<Value, Failure> {
    let editor = open(request, path).await?;
    let size: f64 = request.option("size").unwrap_or("1024").parse()?;
    if !SIZES.contains(&size) {
        return Err(format!("--size goes from {} to {}", SIZES.start(), SIZES.end()).into());
    }
    let (yaw, pitch) = request.option("view").unwrap_or("30,25").split_once(',').ok_or("--view needs YAW,PITCH")?;
    let mut stage = Stage::default();
    if request.option("wireframe").is_some() {
        stage.display.faces = FaceStyle::Wireframe;
    }
    stage.refresh(&editor);
    let camera = stage.fitting(Camera::turned(yaw.parse()?, pitch.parse()?), size, size);
    let area = Area { width: size, height: size, ..Area::default() };
    let theme = Theme { ink: [0.1, 0.1, 0.12], held: [0.98, 0.78, 0.04], on_held: [0.1, 0.1, 0.12] };
    let view = stage.view(Frame { camera, area }, &theme);
    let drawn = Renderer::new().await?.picture(stage.scene(), &view).await.ok_or("The graphics chip went away")?;

    let mut encoder = png::Encoder::new(std::fs::File::create(picture)?, drawn.width, drawn.height);
    encoder.set_color(png::ColorType::Rgba);
    let pixels: Vec<u8> = drawn.straight().collect();
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(json!({ "picture": picture, "width": drawn.width, "height": drawn.height }))
}
