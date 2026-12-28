//! The part editor on the command line: the same commands as on the page, for files, scripts and agents.

mod desk;
mod disk;
mod pack;
mod serve;

use std::collections::BTreeSet;
use std::io::Write;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use desk::{Desk, read_settings, write};
use editor::{FaceStyle, PREFERENCES, Preference, Request as Asked, Stage, Theme, Viewing, commands};
use ldraw::{IssueKind, Kind, Layer};
use serde_json::{Value, json};
use tools::{Field, Selection, Setup};
use viewport::{Area, Camera, Frame, Renderer};

const HELP: &str = "\
Usage:
  cli help                                 this
  cli commands                             all commands and their settings, as JSON
  cli run COMMAND [PART] [NAME=VALUE]...   does something with a part and writes what it changed
  cli check PATH...                        what is wrong with parts, or with all parts in folders
  cli fix PART [KIND]...                   repairs these kinds of problems, or all that need no decision
  cli find WORDS...                        files whose name or title has all words
  cli picture PART PICTURE.png             draws a part
  cli settings [NAME=VALUE]...             shows the stored settings, or changes them
  cli pack FOLDER                          makes packs of the libraries, as the page needs them
  cli serve [FOLDER]                       gives the page out to this computer (dist)
Options:
  --library PLACE      the LDraw library (else the folder in the variable LDRAWDIR)
  --unofficial PLACE   parts that wait for their release
                       A library is a folder, a folder with packs, or for `pack` also a ZIP archive.
  --project FOLDER     the project, in which new files are made
  --settings FILE      stored settings, for example the name for headers (part-editor/settings.json where this
                       computer keeps settings); `settings --from FILE` reads others, also the original program's
  --lines 9,13-20      selects lines before the command
  --out FILE           write the shown part, archive or settings here instead
  --replace            files with other content may be replaced
  --size PIXELS        width and height of the picture (1024)
  --view YAW,PITCH     from where the part is seen, in degrees (30,25)
  --wireframe          only edges and borders of surfaces
  --port NUMBER        where `serve` listens (any free one)";

/// Pixels that a picture can be wide and high; every graphics chip can draw these.
const SIZES: RangeInclusive<f64> = 1.0..=8192.0;

type Failure = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned()).collect();
    let answer = pollster::block_on(answer(&words));
    let is_done = answer.is_ok();
    let answer = answer.unwrap_or_else(|error| json!({ "error": error.to_string() }));
    // Whoever asked may have heard enough.
    let _ = writeln!(std::io::stdout(), "{answer}");
    if is_done { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// What was asked for: words and options.
struct Request<'a> {
    words: Vec<&'a str>,
    options: Vec<(&'a str, &'a str)>,
}

impl<'a> Request<'a> {
    fn read(given: &'a [String]) -> Result<Self, Failure> {
        const WITH_VALUE: [&str; 10] =
            ["library", "unofficial", "project", "settings", "from", "lines", "out", "size", "view", "port"];
        let mut request = Self { words: Vec::new(), options: Vec::new() };
        let mut given = given.iter().map(String::as_str);
        while let Some(word) = given.next() {
            match word.strip_prefix("--") {
                Some(name @ ("wireframe" | "replace")) => request.options.push((name, "")),
                Some(name) if WITH_VALUE.contains(&name) => {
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

    fn out(&self) -> Option<&'a Path> {
        self.option("out").map(Path::new)
    }

    /// Where settings are stored.
    fn settings(&self) -> Result<PathBuf, Failure> {
        let home = || Some(std::env::home_dir()?.join(".config"));
        let folder = || std::env::var_os("XDG_CONFIG_HOME").or_else(|| std::env::var_os("APPDATA")).map(PathBuf::from);
        let usual = || Some(folder().or_else(home)?.join("part-editor/settings.json"));
        Ok(self.option("settings").map(PathBuf::from).or_else(usual).ok_or("Name a file: --settings FILE")?)
    }
}

async fn answer(words: &[String]) -> Result<Value, Failure> {
    let request = Request::read(words)?;
    match &request.words[..] {
        ["help"] => Ok(json!({ "help": HELP.lines().collect::<Vec<_>>() })),
        ["commands"] => Ok(list()),
        ["run", command, words @ ..] => run(&request, command, words).await,
        ["check", first, rest @ ..] => check(&request, &[&[*first], rest].concat()).await,
        ["fix", part, kinds @ ..] => fix(&request, part, kinds).await,
        ["find", words @ ..] => find(&request, &words.join(" ")).await,
        ["picture", part, picture] => draw(&request, Path::new(part), Path::new(picture)).await,
        ["settings", changes @ ..] => settings(&request, changes).await,
        ["pack", folder] => {
            let layers = [(Layer::Official, "library"), (Layer::Unofficial, "unofficial")];
            let sources: Vec<_> =
                layers.iter().filter_map(|(layer, name)| Some((*layer, request.option(name)?))).collect();
            if sources.is_empty() {
                return Err("Say where the library is: --library PLACE".into());
            }
            pack::make(Path::new(folder), &sources).await
        }
        ["serve", folder @ ..] => {
            let port = request.option("port").unwrap_or("0").parse()?;
            serve::serve(Path::new(folder.first().unwrap_or(&"dist")), port)?;
            Ok(Value::Null)
        }
        _ => Err(HELP.into()),
    }
}

fn list() -> Value {
    let editor = editor::Editor::new();
    commands()
        .map(|command| {
            let usual = command.usual_setup(&editor);
            let fields: Vec<Value> = command.fields().iter().map(|field| describe(field, &usual[field.id])).collect();
            json!({ "command": command.id, "title": command.title, "formerly": command.formerly,
                "keys": command.keys, "settings": fields })
        })
        .collect()
}

fn describe(field: &Field, usual: &str) -> Value {
    let values = match field.kind {
        tools::Kind::Number { least, most, .. } => json!([least.to_string(), most.to_string()]),
        tools::Kind::Switch => json!(["false", "true"]),
        tools::Kind::Choice(choices) => choices.iter().map(|choice| choice.id).collect(),
        tools::Kind::Text => Value::Null,
    };
    json!({ "name": field.id, "title": field.label, "help": field.help, "usual": usual, "values": values })
}

/// Splits `NAME=VALUE`.
fn read_setup(words: &[&str]) -> Result<Setup, Failure> {
    let pair = |word: &&str| {
        let (name, value) = word.split_once('=').ok_or(format!("{word} is not NAME=VALUE"))?;
        Ok((name.to_owned(), value.to_owned()))
    };
    words.iter().map(pair).collect()
}

/// The numbers of lines, for example `9,13-20`. The first line of a file is 1.
fn read_lines(text: &str) -> Result<Vec<RangeInclusive<usize>>, Failure> {
    let range = |part: &str| {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        Ok(from.trim().parse()?..=to.trim().parse()?)
    };
    text.split(',').map(range).collect()
}

async fn run(request: &Request<'_>, command: &str, words: &[&str]) -> Result<Value, Failure> {
    let (part, words) = match words {
        [part, rest @ ..] if !part.contains('=') || Path::new(part).is_file() => (Some(*part), rest),
        words => (None, words),
    };
    let mut desk = Desk::new(request).await?;
    if let Some(part) = part {
        desk.open(Path::new(part)).await?;
    }
    if let (Some(lines), Some(part)) = (request.option("lines"), desk.editor.part()) {
        let document = part.document();
        let wanted = read_lines(lines)?;
        let numbered =
            (1..).zip(document.lines()).filter(|(number, _)| wanted.iter().any(|range| range.contains(number)));
        let lines: BTreeSet<_> = numbered.map(|(_, line)| line.id()).collect();
        desk.editor.select(Selection { lines, ..Selection::default() })?;
    }
    let done = desk.editor.run_with(&mut Viewing::default(), command, &read_setup(words)?)?;
    let mut counts = Vec::new();
    if let Some(job) = desk.editor.job() {
        desk.editor.answer(job.run(&|_| {}))?;
        counts = desk.editor.apply_tool()?.output.counts.iter().map(ToString::to_string).collect();
    }
    let mut out = request.out();
    let mut written = Vec::new();
    match &done.request {
        None | Some(Asked::Save(_)) => {}
        // Saving under a new name was asked for with everything it needs, and opening has happened.
        Some(Asked::Open) if part.is_some() => {}
        Some(Asked::Export { name, .. }) => {
            let part = desk.editor.part().ok_or("Name a part")?;
            let archive = desk.shelves.archive(desk.editor.library(), part.home(), part.document()).await;
            let to = out.take().or(name.as_deref().map(Path::new)).ok_or("Name the archive: --out FILE.zip")?;
            write(to, &archive.content).await?;
            return Ok(json!({ "files": [to], "missing": archive.missing }));
        }
        Some(Asked::CopyToUnofficial(_, with)) => {
            let part = desk.editor.part().ok_or("Name a part")?;
            let files = desk.shelves.copies(desk.editor.library(), part.home(), part.document(), *with).await;
            let replaced: Vec<&str> = desk.shelves.replaced(&files).await.iter().map(|home| &*home.path).collect();
            if !replaced.is_empty() && request.option("replace").is_none() {
                return Err(format!("These exist with other content, see --replace: {}", replaced.join(", ")).into());
            }
            for (home, content) in files {
                desk.shelves.write(&home, &content).await?;
                written.push(home.path);
            }
        }
        Some(Asked::NewProject(name)) => {
            let project = free(name.into())?;
            for folder in Kind::ALL.map(Kind::folder).into_iter().chain(["parts/textures"]) {
                std::fs::create_dir_all(project.join(folder))?;
            }
            return Ok(json!({ "project": project }));
        }
        Some(Asked::RenameProject(name)) => {
            let project = desk.project.ok_or("Name the folder of the project: --project FOLDER")?;
            let to = free(project.with_file_name(name))?;
            std::fs::rename(&project, &to)?;
            return Ok(json!({ "project": to }));
        }
        Some(asked) => {
            if !desk.settings.answer(asked)? {
                return Err(format!("Only the page can do {command}").into());
            }
            return keep(request, &desk.settings).await;
        }
    }
    let (changed, files) = desk.finish(out).await?;
    written.extend(files);
    Ok(json!({ "changed": changed, "message": done.message, "result": counts, "files": written }))
}

/// A path that nobody has yet.
fn free(path: PathBuf) -> Result<PathBuf, Failure> {
    if path.exists() { Err(format!("There is another {}", path.display()).into()) } else { Ok(path) }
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
    let mut desk = Desk::with_library(request).await?;
    let mut problems = Vec::new();
    let paths = parts_at(paths)?;
    for path in &paths {
        let id = desk.open(path).await?;
        let Some(part) = desk.editor.part() else { continue };
        problems.extend(desk.editor.issues().iter().map(|issue| {
            json!({ "file": path, "line": issue.line.and_then(|line| part.document().position(line)).map(|at| at + 1),
                "severity": issue.kind.severity(), "kind": issue.kind, "problem": issue.words(part.document()),
                "fix": issue.kind.repair().words() })
        }));
        desk.editor.close(id);
    }
    Ok(json!({ "parts": paths.len(), "problems": problems }))
}

/// Repairs some kinds of problems of a part, or all that need no decision.
async fn fix(request: &Request<'_>, part: &str, kinds: &[&str]) -> Result<Value, Failure> {
    if kinds.is_empty() {
        return run(request, "fix-all", &[part]).await;
    }
    let known =
        |kind: &&str| serde_json::from_value(json!(kind)).map_err(|_| format!("There is no kind of problem {kind}"));
    let kinds: Vec<IssueKind> = kinds.iter().map(known).collect::<Result<_, _>>()?;
    let mut desk = Desk::with_library(request).await?;
    desk.open(Path::new(part)).await?;
    let mut issues = desk.editor.issues().to_vec();
    issues.retain(|issue| kinds.contains(&issue.kind));
    let fixed = desk.editor.fix(&issues)?;
    let left = desk.editor.issues().len();
    let (changed, files) = desk.finish(request.out()).await?;
    Ok(json!({ "changed": changed, "fixed": fixed, "left": left, "files": files }))
}

async fn find(request: &Request<'_>, words: &str) -> Result<Value, Failure> {
    let mut desk = Desk::new(request).await?;
    let titles = desk.shelves.titles(desk.editor.library().untitled().cloned()).await;
    desk.editor.update_library(|library| titles.into_iter().for_each(|(file, title)| library.list_titled(file, title)));
    let found = desk.editor.library().search(words);
    let file = |(file, title): &(&ldraw::FileKey, &str)| json!({ "file": file.path, "title": title, "in": file.layer });
    Ok(found.iter().map(file).collect())
}

/// Shows or changes what is stored.
async fn settings(request: &Request<'_>, changes: &[&str]) -> Result<Value, Failure> {
    // Only the own ones may not be there yet.
    let from = request.option("from").map(std::fs::canonicalize).transpose()?;
    let is_other = from.is_some();
    let mut settings = read_settings(&from.map_or_else(|| request.settings(), Ok)?)?;
    for (name, value) in read_setup(changes)? {
        Preference::named(&name)?.write(&mut settings, &value)?;
    }
    if !changes.is_empty() || is_other || request.out().is_some() {
        return keep(request, &settings).await;
    }
    Ok(show(&settings))
}

fn show(settings: &editor::Settings) -> Value {
    PREFERENCES.iter().map(|preference| describe(&preference.field, &preference.read(settings))).collect()
}

async fn keep(request: &Request<'_>, settings: &editor::Settings) -> Result<Value, Failure> {
    let to = request.out().map(PathBuf::from).unwrap_or(request.settings()?);
    write(&to, settings.write().as_bytes()).await?;
    Ok(json!({ "files": [to], "settings": show(settings) }))
}

async fn draw(request: &Request<'_>, path: &Path, picture: &Path) -> Result<Value, Failure> {
    let mut desk = Desk::new(request).await?;
    desk.open(path).await?;
    let size: f64 = request.option("size").unwrap_or("1024").parse()?;
    if !SIZES.contains(&size) {
        return Err(format!("--size goes from {} to {}", SIZES.start(), SIZES.end()).into());
    }
    let (yaw, pitch) = request.option("view").unwrap_or("30,25").split_once(',').ok_or("--view needs YAW,PITCH")?;
    let mut stage = Stage::default();
    if request.option("wireframe").is_some() {
        stage.display.faces = FaceStyle::Wireframe;
    }
    stage.refresh(&desk.editor);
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
