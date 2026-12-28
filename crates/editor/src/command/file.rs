use ldraw::{Kind, Layer};
use tools::{Choice, Field, SettingValue, Setup};

use super::Action::{self, Do, Page};
use super::{Command, Copying, Done, Form, Request, Screen};
use crate::project::{extract, new_part};
use crate::settings::whole;
use crate::{Editor, Home, OwnColours, Part, Problem, Step, Viewing, WrongName};

type Outcome = Result<Done, Problem>;

const KINDS: &[Choice] = &[
    Choice { id: "part", label: "Part" },
    Choice { id: "subpart", label: "Subpart" },
    Choice { id: "primitive", label: "Primitive" },
    Choice { id: "fine-primitive", label: "Primitive with 48 segments" },
    Choice { id: "coarse-primitive", label: "Primitive with 8 segments" },
];
const OWN_COLOURS: tools::Kind = whole(1, OwnColours::MOST as i128);

const fn text(id: &'static str, label: &'static str, help: &'static str) -> Field {
    Field::new(id, label, help, tools::Kind::Text)
}

const KIND: Field =
    Field::new("kind", "What it is", "It decides the folder and what the header says.", tools::Kind::Choice(KINDS));
const NAME: Field = text("name", "File name", "");
const TITLE: Field = text("title", "What people call it", "The first line, for example “Brick 2 x 4”.");
const PROJECT: Field = text("name", "Name of the project", "");
const CUT: Field = Field::new("cut", "Use it in place of the selection", "", tools::Kind::Switch);
const WITH: Field = Field::new("with", "Together with", "", Copying::KIND);
const WAITING: Field =
    text("name", "Name of the part", "It is taken from the parts that wait for their release at LDraw.org.");
const KEEP: Field = Field::new("keep", "Keep its files as a project", "", tools::Kind::Switch);
const COLOUR: Field =
    text("colour", "Colour", "A number of the colour table, or 0x2 and six digits for red, green and blue.");
const SIZE: Field = Field::new("size", "How many", "", OWN_COLOURS);

const fn ask(
    fields: &'static [Field],
    usual: fn(&Editor, &Viewing) -> Setup,
    run: fn(&mut Editor, &mut Viewing, &Setup) -> Outcome,
) -> Action {
    Action::Ask(Form { fields, usual, run })
}

const fn file(id: &'static str, title: &'static str, action: Action) -> Command {
    Command::new(super::Group::File, id, title, action)
}

/// A command that every window can do by itself.
const fn program(id: &'static str, title: &'static str, action: Action) -> Command {
    Command::new(super::Group::Program, id, title, action)
}

pub(super) const COMMANDS: &[Command] = &[
    file(
        "new",
        "New part",
        ask(&[KIND, NAME, TITLE], |_, _| setup([("kind", "part"), ("name", ""), ("title", "")]), new),
    )
    .was(&["New Part File"])
    .on(&["Ctrl+N", "Alt+N"]),
    file("draft", "New draft", Do(draft)).was(&["New Draft"]).on(&["Alt+Shift+N"]),
    program("open", "Open", Page(&Request::Open)).was(&["Open Part File", "Open DAT File"]).on(&["Ctrl+O"]),
    program("import", "Import an STL file", Page(&Request::Open)).was(&["Open STL"]),
    program("recent", "Open again", Page(&Request::Show(Screen::Recent)))
        .was(&["Last opened Files/Projects"])
        .on(&["Alt+O"]),
    file("save", "Save", Do(save)).on(&["Ctrl+S"]).when(has_change),
    file("save-as", "Save as", ask(&[KIND, NAME], present_home, save_as)).on(&["Ctrl+Shift+S"]).when(has_part),
    file("save-all", "Save everything", Do(|editor, _| page(Request::Save(editor.changed().map(Part::id).collect()))))
        .was(&["Save All"])
        .on(&["Alt+Shift+S"])
        .when(|editor| editor.changed().next().is_some()),
    file(
        "save-project",
        "Save the project",
        Do(|editor, _| page(Request::Save(in_project(editor).map(Part::id).collect()))),
    )
    .was(&["Save Project Or Selection"])
    .when(|editor| in_project(editor).next().is_some()),
    file(
        "export",
        "Save a copy with all its files",
        Do(|editor, _| page(Request::Export { part: editor.shown()?.id(), name: None })),
    )
    .was(&["Save As ZIP"])
    .when(has_part),
    file("rename", "Rename or move", ask(&[KIND, NAME], present_home, rename))
        .was(&["Rename / Move"])
        .on(&["Shift+F2"])
        .when(has_part),
    file("revert", "Back to the saved version", Do(revert))
        .was(&["Revert All Changes / Reload"])
        .when(|editor| editor.part().is_some_and(|part| part.is_changed() && !part.is_new())),
    file("close", "Close", Do(|editor, _| page(Request::Close(editor.shown()?.id()))))
        .was(&["Close", "Close tab"])
        .on(&["Alt+W"])
        .when(has_part),
    program("next-part", "Next open part", Do(|editor, _| step(editor, 1))).on(&["Alt+PageDown"]).when(has_part),
    program(
        "previous-part",
        "Previous open part",
        Do(|editor, _| step(editor, editor.parts().len().saturating_sub(1))),
    )
    .on(&["Alt+PageUp"])
    .when(has_part),
    file("move-part-left", "Move this part to the left", Do(|editor, _| shift(editor, |at| at.saturating_sub(1))))
        .on(&["Alt+Shift+PageUp"])
        .when(has_part),
    file("move-part-right", "Move this part to the right", Do(|editor, _| shift(editor, |at| at + 1)))
        .on(&["Alt+Shift+PageDown"])
        .when(has_part),
    file("subfile", "Subfile from the selection", ask(&[Field { help: "", ..KIND }, NAME, CUT], subfile_home, subfile))
        .was(&["Create a Subpart (from the selection in the 3D view)"])
        .when(has_lines),
    file("compile-subfiles", "Blocks of subfiles to their files", Do(compile_subfiles))
        .was(&["Update/Compile Subfile Data"])
        .when(has_part),
    file(
        "copy-to-unofficial",
        "Copy to the unofficial library",
        ask(&[WITH], |_, _| setup([("with", "needed")]), copy),
    )
    .was(&["Copy To Unofficial Library"])
    .when(has_part),
    file(
        "new-project",
        "New project",
        ask(&[PROJECT], |_, _| setup([("name", "")]), |_, _, setup| page(Request::NewProject(project_name(setup)?))),
    )
    .was(&["New Project"]),
    program("open-project", "Open a project", Page(&Request::Show(Screen::Recent))).was(&["Open Project"]),
    file(
        "rename-project",
        "Rename the project",
        ask(&[PROJECT], |_, _| setup([("name", "")]), |_, _, setup| page(Request::RenameProject(project_name(setup)?))),
    )
    .was(&["Rename / Move"]),
    file("synchronise", "Look for changed files", Page(&Request::Synchronise))
        .was(&["Synchronise Folders / Editor Content"])
        .on(&["Alt+R"]),
    file(
        "review",
        "Review someone's part",
        ask(&[WAITING, KEEP], |_, _| setup([("name", ""), ("keep", "true")]), review),
    )
    .was(&["Part Review"]),
    file("end-review", "End the review", Page(&Request::EndReview)).was(&["End Review"]),
    program("theme", "Light or dark", Page(&Request::Toggle("theme"))).was(&["Theme"]),
    program("settings", "Settings", Page(&Request::Show(Screen::Settings))).was(&["Options"]).on(&["Ctrl+,"]),
    program("keys", "Keys", Page(&Request::Show(Screen::Keys))).was(&["Shortkeys"]),
    program("help", "The most important keys", Page(&Request::Show(Screen::Help)))
        .was(&["Show Help (Infographic)", "Cheat sheet"])
        .on(&["F1", "?"]),
    program("about", "About this program", Page(&Request::Show(Screen::About))).was(&["Splash screen"]),
    program("messages", "What went wrong", Page(&Request::Show(Screen::Messages))).was(&["Show Error Logs"]),
    program("save-settings", "Save the settings to a file", Page(&Request::SaveSettings)).was(&["Save User Settings"]),
    program("load-settings", "Load settings from a file", Page(&Request::LoadSettings)).was(&["Load User Settings"]),
    program("reset-settings", "Reset all settings", Page(&Request::ResetSettings))
        .was(&["Reset All Settings On Restart"]),
    program("colour", "Colour the selection", ask(&[COLOUR], last_colour, colour))
        .was(&["Colour the selection", "Direct Colour"])
        .when(has_lines),
    program("colour-table", "Table of all colours", Page(&Request::Show(Screen::Colours))).was(&["Show Colour Table"]),
    program("save-palette", "Save the own colours to a file", Page(&Request::SavePalette)).was(&["Save Palette"]),
    program("load-palette", "Load own colours from a file", Page(&Request::LoadPalette)).was(&["Load Palette"]),
    program(
        "resize-palette",
        "Number of own colours",
        ask(
            &[SIZE],
            |_, _| setup([("size", "17")]),
            |_, _, setup| {
                page(Request::ResizePalette(
                    SettingValue::read(&setup["size"], &OWN_COLOURS).ok_or_else(|| wrong("size"))?,
                ))
            },
        ),
    )
    .was(&["Set Palette Size"]),
    program(
        "reset-palette",
        "Usual own colours",
        Do(|_, _| page(Request::Set("palette", OwnColours::default().write()))),
    )
    .was(&["Reset Palette"]),
    program("choose-colours", "Use another colour file", Page(&Request::ChooseColours)).was(&["Select ldconfig.ldr"]),
    program("usual-colours", "Use the official colours", Page(&Request::UsualColours)).was(&["Download ldconfig.ldr"]),
    program("project-folder", "Work in a folder of this device", Page(&Request::ChooseFolder(Layer::Project)))
        .was(&["Authoring folder"]),
    program(
        "unofficial-folder",
        "Choose the folder of the unofficial library",
        Page(&Request::ChooseFolder(Layer::Unofficial)),
    )
    .was(&["Unofficial folder"]),
    program(
        "official-folder",
        "Choose the folder of the official library",
        Page(&Request::ChooseFolder(Layer::Official)),
    )
    .was(&["LDraw folder"]),
    program("usual-libraries", "Use the usual libraries again", Page(&Request::UsualLibraries)),
    program("keep-library", "Keep the whole library on this device", Page(&Request::KeepLibrary)),
    program("second-window", "Second window", Page(&Request::SecondWindow))
        .was(&["Open Text Editor Window"])
        .when(has_part),
];

fn has_part(editor: &Editor) -> bool {
    editor.part().is_some()
}

fn has_change(editor: &Editor) -> bool {
    editor.part().is_some_and(Part::is_changed)
}

fn has_lines(editor: &Editor) -> bool {
    editor.part().is_some_and(|part| !part.selection().lines.is_empty())
}

fn in_project(editor: &Editor) -> impl Iterator<Item = &Part> {
    editor.changed().filter(|part| part.home().layer == Layer::Project)
}

#[expect(clippy::unnecessary_wraps, reason = "it ends what can fail")]
fn page(request: Request) -> Outcome {
    Ok(Done::asked(request))
}

fn wrong(id: &str) -> Problem {
    tools::WrongSetting { id: id.into() }.into()
}

fn setup<const N: usize>(values: [(&str, &str); N]) -> Setup {
    values.into_iter().map(|(id, value)| (id.to_owned(), value.to_owned())).collect()
}

/// The place in the project that a form describes. A name without the ending of a part gets the usual one.
fn read_home(setup: &Setup) -> Result<Home, Problem> {
    let name = setup["name"].trim();
    let is_whole = [".dat", ".ldr"].iter().any(|ending| name.to_ascii_lowercase().ends_with(ending));
    let ending = if name.is_empty() || is_whole { "" } else { ".dat" };
    let name = format!("{name}{ending}");
    crate::check_name(&name)?;
    let kind = KINDS.iter().zip(Kind::ALL).find(|(choice, _)| choice.id == setup["kind"]);
    Ok(Home::new(Layer::Project, kind.ok_or_else(|| wrong("kind"))?.1, &name))
}

/// The name and the kind that a part has now.
fn present_home(editor: &Editor, _: &Viewing) -> Setup {
    let (kind, name) = editor.part().map_or((Kind::Part, ""), |part| (part.home().kind(), part.name()));
    setup([("kind", KINDS[kind as usize].id), ("name", name)])
}

fn subfile_home(editor: &Editor, _: &Viewing) -> Setup {
    let name = editor.part().map_or("", Part::name);
    let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    setup([("kind", "subpart"), ("name", &format!("{name}s01.dat")), ("cut", "true")])
}

fn last_colour(editor: &Editor, _: &Viewing) -> Setup {
    setup([("colour", &editor.colour.to_string())])
}

fn project_name(setup: &Setup) -> Result<String, Problem> {
    let name = setup["name"].trim();
    crate::check_name(name)?;
    // These are the folders inside of a project.
    if ["parts", "s", "p", "48", "8"].contains(&&*name.to_ascii_lowercase()) {
        return Err(WrongName::NotAllowed(name.to_owned()).into());
    }
    Ok(name.to_owned())
}

fn new(editor: &mut Editor, _: &mut Viewing, setup: &Setup) -> Outcome {
    let home = read_home(setup)?;
    let document = new_part(&editor.author, home.kind(), home.name(), setup["title"].trim());
    editor.create(home, document).map(|_| Done::default())
}

fn draft(editor: &mut Editor, _: &mut Viewing) -> Outcome {
    let home = editor.free_draft().ok_or(Problem::Nothing("free name"))?;
    let document = new_part(&editor.author, Kind::Part, home.name(), "");
    editor.create(home, document).map(|_| Done::default())
}

fn save(editor: &mut Editor, _: &mut Viewing) -> Outcome {
    let part = editor.shown()?;
    // Nobody has chosen the name of a draft.
    page(if part.is_draft() { Request::Ask("save-as") } else { Request::Save(vec![part.id()]) })
}

fn save_as(editor: &mut Editor, _: &mut Viewing, setup: &Setup) -> Outcome {
    let (part, name) = (editor.shown()?, setup["name"].trim());
    let id = part.id();
    if name.to_ascii_lowercase().ends_with(".zip") {
        return page(Request::Export { part: id, name: Some(name.to_owned()) });
    }
    let home = read_home(setup)?;
    let is_same = home.key().path == part.home().key().path;
    let id = if is_same && !part.is_read_only() {
        id
    } else if is_same || part.is_new() {
        editor.rename(id, home).map(|()| id)?
    } else {
        editor.copy_as(id, home)?
    };
    page(Request::Save(vec![id]))
}

fn rename(editor: &mut Editor, _: &mut Viewing, setup: &Setup) -> Outcome {
    let (part, mut home) = (editor.shown()?, read_home(setup)?);
    match part.home().layer {
        // A file that isn't in any project stays in its folder.
        Layer::Beside => home = Home { layer: Layer::Beside, path: home.name().to_owned() },
        Layer::Unofficial => home.layer = Layer::Unofficial,
        Layer::Project | Layer::Official => {}
    }
    editor.rename(part.id(), home).map(|()| Done::said("The file follows when you save"))
}

fn revert(editor: &mut Editor, _: &mut Viewing) -> Outcome {
    editor.revert(editor.shown()?.id())?;
    Ok(Done::said("The part is as it was saved. Undo brings your changes back"))
}

fn step(editor: &mut Editor, by: usize) -> Outcome {
    let next = (editor.active + by) % editor.parts().len().max(1);
    if let Some(id) = editor.parts().get(next).map(Part::id) {
        editor.show(id);
    }
    Ok(Done::default())
}

fn shift(editor: &mut Editor, to: fn(usize) -> usize) -> Outcome {
    editor.move_part(editor.shown()?.id(), to(editor.active));
    Ok(Done::default())
}

fn subfile(editor: &mut Editor, _: &mut Viewing, setup: &Setup) -> Outcome {
    let (part, home) = (editor.shown()?, read_home(setup)?);
    let id = part.id();
    let extracted = extract(part.document(), &part.selection().lines, &editor.author, home.kind(), home.name());
    let extracted = extracted.ok_or(Problem::NothingSelected)?;
    editor.create(home, extracted.document)?;
    if setup["cut"] == "true" {
        editor.edit_part(id, &extracted.edit, Step::New)?;
    }
    Ok(Done::default())
}

/// Every file of a block is opened or gets its new content, but nothing is saved.
fn compile_subfiles(editor: &mut Editor, _: &mut Viewing) -> Outcome {
    let (count, wrong) = editor.update_subfiles(true)?;
    let lines = wrong.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
    let wrong = match (count, lines.as_str()) {
        (0, "") => return Err(Problem::Nothing("changed block of a subfile")),
        (_, "") => String::new(),
        (_, lines) => format!(". The blocks in these lines can't be read: {lines}"),
    };
    Ok(Done::said(format!("{count} subfile{} updated, not saved yet{wrong}", if count == 1 { "" } else { "s" })))
}

fn copy(editor: &mut Editor, _: &mut Viewing, setup: &Setup) -> Outcome {
    let with = Copying::read(&setup["with"], &Copying::KIND).ok_or_else(|| wrong("with"))?;
    page(Request::CopyToUnofficial(editor.shown()?.id(), with))
}

fn review(_: &mut Editor, _: &mut Viewing, setup: &Setup) -> Outcome {
    let name = setup["name"].trim().to_lowercase().replace('\\', "/");
    let name = name.rsplit('/').next().unwrap_or_default();
    let name = name.strip_suffix(".dat").unwrap_or(name);
    crate::check_name(name)?;
    let name = format!("{name}.dat");
    if name.len() > 64 {
        return Err(WrongName::NotAllowed(name).into());
    }
    page(Request::Review { name, is_kept: setup["keep"] == "true" })
}

fn colour(editor: &mut Editor, _: &mut Viewing, setup: &Setup) -> Outcome {
    let colour = crate::read_colour(&setup["colour"]).ok_or_else(|| wrong("colour"))?;
    editor.colour = colour;
    editor.colour_selection(colour).map(|()| Done::default())
}
