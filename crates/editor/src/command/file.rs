use ldraw::{Kind, Layer};
use tools::{Choice, Field, SettingValue, Setup};

use super::{Action, Command, Copying, Done, Form, Group, Request, Screen};
use crate::project::{extract, new_part, spread};
use crate::settings::whole;
use crate::{Editor, Home, OwnColours, Part, PartId, Problem, Step, Viewing};

const fn command(
    id: &'static str,
    title: &'static str,
    formerly: &'static [&'static str],
    keys: &'static [&'static str],
    ready: fn(&Editor) -> bool,
    action: Action,
) -> Command {
    Command { id, title, formerly, group: Group::File, keys, ready, action }
}

/// Something that the program around the editor does by itself.
macro_rules! ask_for {
    ($request:expr) => {
        Action::Do(|_, _| Ok(Done::asked($request)))
    };
}

/// The same with the part that is worked on.
macro_rules! ask_with_part {
    ($request:expr) => {
        Action::Do(|editor, _| Ok(Done::asked($request(shown(editor)?))))
    };
}

fn always(_: &Editor) -> bool {
    true
}

fn has_part(editor: &Editor) -> bool {
    editor.part().is_some()
}

fn has_change(editor: &Editor) -> bool {
    editor.part().is_some_and(Part::is_changed)
}

fn shown(editor: &Editor) -> Result<PartId, Problem> {
    Ok(editor.part().ok_or(Problem::NoPart)?.id())
}

const KIND: Field = Field {
    id: "kind",
    label: "What it is",
    help: "It decides the folder and what the header says.",
    kind: tools::Kind::Choice(&[
        Choice { id: "part", label: "Part" },
        Choice { id: "subpart", label: "Subpart" },
        Choice { id: "primitive", label: "Primitive" },
        Choice { id: "fine-primitive", label: "Primitive with 48 segments" },
        Choice { id: "coarse-primitive", label: "Primitive with 8 segments" },
    ]),
};

const fn text(id: &'static str, label: &'static str, help: &'static str) -> Field {
    Field { id, label, help, kind: tools::Kind::Text }
}

const NAME: Field = text("name", "File name", "");

fn read_kind(setup: &Setup) -> Result<Kind, Problem> {
    let chosen = &setup["kind"];
    let tools::Kind::Choice(choices) = KIND.kind else { return Ok(Kind::Part) };
    let known = choices.iter().zip(Kind::ALL).find(|(choice, _)| choice.id == chosen);
    known.map(|(_, kind)| kind).ok_or_else(|| tools::WrongSetting { id: "kind".into() }.into())
}

fn setup<const N: usize>(values: [(&str, &str); N]) -> Setup {
    values.into_iter().map(|(id, value)| (id.to_owned(), value.to_owned())).collect()
}

/// The place in the project that a form describes.
fn read_home(setup: &Setup) -> Result<Home, Problem> {
    let name = setup["name"].trim();
    let ending = if name.is_empty() || name.to_ascii_lowercase().ends_with(".dat") { "" } else { ".dat" };
    let name = format!("{name}{ending}");
    crate::check_name(&name)?;
    Ok(Home::new(Layer::Project, read_kind(setup)?, &name))
}

/// The name and the kind that a part has now.
fn present_home(editor: &Editor) -> Setup {
    let home = editor.part().map(Part::home);
    let kind = Kind::ALL.into_iter().position(|kind| home.is_some_and(|home| home.kind() == kind)).unwrap_or(0);
    let tools::Kind::Choice(choices) = KIND.kind else { return Setup::default() };
    setup([("kind", choices[kind].id), ("name", home.map_or("", Home::name))])
}

const fn form(
    fields: &'static [Field],
    usual: fn(&Editor) -> Setup,
    run: fn(&mut Editor, &mut Viewing, &Setup) -> Result<Done, Problem>,
) -> Action {
    Action::Ask(Form { fields, usual, run })
}

pub(super) const COMMANDS: &[Command] = &[
    command(
        "new",
        "New part",
        &["New Part File"],
        &["Ctrl+N", "Alt+N"],
        always,
        form(
            &[KIND, NAME, text("title", "What people call it", "The first line, for example “Brick 2 x 4”.")],
            |_| setup([("kind", "part"), ("name", ""), ("title", "")]),
            |editor, _, setup| {
                let (home, kind) = (read_home(setup)?, read_kind(setup)?);
                let document = new_part(&editor.author, kind, home.name(), setup["title"].trim());
                editor.create(home, document).map(|_| Done::default())
            },
        ),
    ),
    command(
        "draft",
        "New draft",
        &["New Draft"],
        &["Alt+Shift+N"],
        always,
        Action::Do(|editor, _| {
            let home = editor.free_draft().ok_or(Problem::Nothing("free name"))?;
            let document = new_part(&editor.author, Kind::Part, home.name(), "");
            editor.create(home, document).map(|_| Done::default())
        }),
    ),
    command("open", "Open", &["Open Part File", "Open DAT File"], &["Ctrl+O"], always, ask_for!(Request::Open)),
    command("import", "Import an STL file", &["Open STL"], &[], always, ask_for!(Request::Open)),
    command(
        "recent",
        "Open again",
        &["Last opened Files/Projects"],
        &["Alt+O"],
        always,
        ask_for!(Request::Show(Screen::Recent)),
    ),
    command(
        "save",
        "Save",
        &[],
        &["Ctrl+S"],
        has_change,
        Action::Do(|editor, _| {
            let part = editor.part().ok_or(Problem::NoPart)?;
            // Nobody has chosen the name of a draft.
            let request = if part.is_draft() { Request::Ask("save-as") } else { Request::Save(vec![part.id()]) };
            Ok(Done::asked(request))
        }),
    ),
    command(
        "save-as",
        "Save as",
        &[],
        &["Ctrl+Shift+S"],
        has_part,
        form(&[KIND, NAME], present_home, |editor, _, setup| {
            let (part, name) = (shown(editor)?, setup["name"].trim());
            if name.to_ascii_lowercase().ends_with(".zip") {
                return Ok(Done::asked(Request::Export { part, name: Some(name.to_owned()) }));
            }
            let (id, home) = (part, read_home(setup)?);
            let part = editor.part().ok_or(Problem::NoPart)?;
            let is_same = home.key().path == part.home().key().path;
            let id = if part.is_new() || is_same {
                if !is_same {
                    editor.rename(id, home)?;
                }
                id
            } else {
                editor.copy_as(id, home)?
            };
            Ok(Done::asked(Request::Save(vec![id])))
        }),
    ),
    command(
        "save-all",
        "Save everything",
        &["Save All"],
        &["Alt+Shift+S"],
        |editor| editor.parts().iter().any(Part::is_changed),
        Action::Do(|editor, _| {
            let changed = editor.parts().iter().filter(|part| part.is_changed() && !part.is_untouched());
            Ok(Done::asked(Request::Save(changed.map(Part::id).collect())))
        }),
    ),
    command(
        "save-project",
        "Save the project",
        &["Save Project Or Selection"],
        &[],
        |editor| in_project(editor).next().is_some(),
        Action::Do(|editor, _| Ok(Done::asked(Request::Save(in_project(editor).collect())))),
    ),
    command(
        "export",
        "Save a copy with all its files",
        &["Save As ZIP"],
        &[],
        has_part,
        ask_with_part!(|part| Request::Export { part, name: None }),
    ),
    command(
        "rename",
        "Rename or move",
        &["Rename / Move"],
        &["Shift+F2"],
        has_part,
        form(&[KIND, NAME], present_home, |editor, _, setup| {
            let (id, mut home) = (shown(editor)?, read_home(setup)?);
            let part = editor.part().ok_or(Problem::NoPart)?;
            match part.home().layer {
                // A file that isn't in any project stays in its folder.
                Layer::Beside => home = Home { layer: Layer::Beside, path: home.name().to_owned() },
                Layer::Unofficial => home.layer = Layer::Unofficial,
                Layer::Project | Layer::Official => {}
            }
            editor.rename(id, home).map(|()| Done::said("The file follows when you save"))
        }),
    ),
    command(
        "revert",
        "Back to the saved version",
        &["Revert All Changes / Reload"],
        &[],
        has_change,
        Action::Do(|editor, _| {
            let part = editor.part().ok_or(Problem::NoPart)?;
            let (id, saved) = (part.id(), part.saved_document().cloned());
            let saved = saved.ok_or(Problem::Nothing("saved version"))?;
            if let Some(home) = editor.part().and_then(Part::saved).cloned() {
                editor.rename(id, home)?;
            }
            editor
                .replace(id, &saved)
                .map(|()| Done::said("The part is as it was saved. Undo brings your changes back"))
        }),
    ),
    command("close", "Close", &["Close"], &["Alt+W"], has_part, ask_with_part!(Request::Close)),
    command(
        "next-part",
        "Next open part",
        &[],
        &["Alt+PageDown"],
        has_part,
        Action::Do(|editor, _| Ok(step(editor, 1))),
    ),
    command(
        "previous-part",
        "Previous open part",
        &[],
        &["Alt+PageUp"],
        has_part,
        Action::Do(|editor, _| {
            let last = editor.parts().len().saturating_sub(1);
            Ok(step(editor, last))
        }),
    ),
    command(
        "move-part-left",
        "Move this part to the left",
        &[],
        &["Alt+Shift+PageUp"],
        has_part,
        Action::Do(|editor, _| Ok(move_shown(editor, |at| at.saturating_sub(1)))),
    ),
    command(
        "move-part-right",
        "Move this part to the right",
        &[],
        &["Alt+Shift+PageDown"],
        has_part,
        Action::Do(|editor, _| Ok(move_shown(editor, |at| at + 1))),
    ),
    command(
        "subfile",
        "Subfile from the selection",
        &["Create a Subpart (from the selection in the 3D view)"],
        &[],
        |editor| editor.part().is_some_and(|part| !part.selection().lines.is_empty()),
        form(
            &[
                Field { help: "", ..KIND },
                NAME,
                Field { id: "cut", label: "Use it in place of the selection", help: "", kind: tools::Kind::Switch },
            ],
            |editor| {
                let name = editor.part().map_or("", Part::name);
                let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
                setup([("kind", "subpart"), ("name", &format!("{name}s01.dat")), ("cut", "true")])
            },
            subfile,
        ),
    ),
    command(
        "compile-subfiles",
        "Blocks of subfiles to their files",
        &["Update/Compile Subfile Data"],
        &[],
        has_part,
        Action::Do(compile_subfiles),
    ),
    command(
        "copy-to-unofficial",
        "Copy to the unofficial library",
        &["Copy To Unofficial Library"],
        &[],
        has_part,
        form(
            &[Field {
                id: "with",
                label: "Together with",
                help: "",
                kind: tools::Kind::Choice(&[
                    Choice { id: "nothing", label: "nothing else" },
                    Choice { id: "needed", label: "the files it needs" },
                    Choice { id: "related", label: "the files it needs and those that need it" },
                ]),
            }],
            |_| setup([("with", "needed")]),
            |editor, _, setup| {
                let with = match &*setup["with"] {
                    "nothing" => Copying::Alone,
                    "needed" => Copying::WithNeeded,
                    "related" => Copying::WithRelated,
                    _ => return Err(tools::WrongSetting { id: "with".into() }.into()),
                };
                Ok(Done::asked(Request::CopyToUnofficial(shown(editor)?, with)))
            },
        ),
    ),
    command(
        "new-project",
        "New project",
        &["New Project"],
        &[],
        always,
        form(
            &[text("name", "Name of the project", "")],
            |_| setup([("name", "")]),
            |_, _, setup| Ok(Done::asked(Request::NewProject(project_name(setup)?))),
        ),
    ),
    command("open-project", "Open a project", &["Open Project"], &[], always, ask_for!(Request::OpenProject)),
    command(
        "rename-project",
        "Rename the project",
        &["Rename / Move"],
        &[],
        always,
        form(
            &[text("name", "Name of the project", "")],
            |_| setup([("name", "")]),
            |_, _, setup| Ok(Done::asked(Request::RenameProject(project_name(setup)?))),
        ),
    ),
    command(
        "synchronise",
        "Look for changed files",
        &["Synchronise Folders / Editor Content"],
        &["Alt+R"],
        always,
        ask_for!(Request::Synchronise),
    ),
    command(
        "review",
        "Review someone's part",
        &["Part Review"],
        &[],
        always,
        form(
            &[
                text(
                    "name",
                    "Name of the part",
                    "It is taken from the parts that wait for their release at LDraw.org.",
                ),
                Field { id: "keep", label: "Keep its files as a project", help: "", kind: tools::Kind::Switch },
            ],
            |_| setup([("name", ""), ("keep", "true")]),
            |_, _, setup| {
                let name = setup["name"].trim().to_lowercase().replace('\\', "/");
                let name = name.rsplit('/').next().unwrap_or_default();
                let name = name.strip_suffix(".dat").unwrap_or(name);
                let file = format!("{name}.dat");
                crate::check_name(name)?;
                if file.len() > 64 {
                    return Err(crate::WrongName::NotAllowed(file).into());
                }
                Ok(Done::asked(Request::Review { name: file, is_kept: setup["keep"] == "true" }))
            },
        ),
    ),
    command("end-review", "End the review", &["End Review"], &[], always, ask_for!(Request::EndReview)),
    command("theme", "Light or dark", &["Theme"], &[], always, ask_for!(Request::Toggle("theme"))),
    command("settings", "Settings", &["Options"], &["Ctrl+,"], always, ask_for!(Request::Show(Screen::Settings))),
    command("keys", "Keys", &["Shortkeys"], &[], always, ask_for!(Request::Show(Screen::Keys))),
    command(
        "help",
        "The most important keys",
        &["Show Help (Infographic)", "Cheat sheet"],
        &["F1", "Shift+?"],
        always,
        ask_for!(Request::Show(Screen::Help)),
    ),
    command("about", "About this program", &["Splash screen"], &[], always, ask_for!(Request::Show(Screen::About))),
    command(
        "messages",
        "What went wrong",
        &["Show Error Logs"],
        &[],
        always,
        ask_for!(Request::Show(Screen::Messages)),
    ),
    command(
        "save-settings",
        "Save the settings to a file",
        &["Save User Settings"],
        &[],
        always,
        ask_for!(Request::SaveSettings),
    ),
    command(
        "load-settings",
        "Load settings from a file",
        &["Load User Settings"],
        &[],
        always,
        ask_for!(Request::LoadSettings),
    ),
    command(
        "reset-settings",
        "Reset all settings",
        &["Reset All Settings On Restart"],
        &[],
        always,
        ask_for!(Request::ResetSettings),
    ),
    command(
        "colour",
        "Colour the selection",
        &["Colour the selection", "Direct Colour"],
        &[],
        |editor| editor.part().is_some_and(|part| !part.selection().lines.is_empty()),
        form(
            &[text("colour", "Colour", "A number of the colour table, or 0x2 and six digits for red, green and blue.")],
            |editor| setup([("colour", &editor.colour.to_string())]),
            |editor, _, setup| {
                let colour = crate::read_colour(&setup["colour"]);
                let colour = colour.ok_or_else(|| tools::WrongSetting { id: "colour".into() })?;
                editor.colour = colour;
                editor.colour_selection(colour).map(|()| Done::default())
            },
        ),
    ),
    command(
        "colour-table",
        "Table of all colours",
        &["Show Colour Table"],
        &[],
        always,
        ask_for!(Request::Show(Screen::Colours)),
    ),
    command(
        "save-palette",
        "Save the own colours to a file",
        &["Save Palette"],
        &[],
        always,
        ask_for!(Request::SavePalette),
    ),
    command(
        "load-palette",
        "Load own colours from a file",
        &["Load Palette"],
        &[],
        always,
        ask_for!(Request::LoadPalette),
    ),
    command(
        "resize-palette",
        "Number of own colours",
        &["Set Palette Size"],
        &[],
        always,
        form(
            &[Field { id: "size", label: "How many", help: "", kind: whole(1, OwnColours::MOST as i128) }],
            |_| setup([("size", "17")]),
            |_, _, setup| {
                let size = SettingValue::read(&setup["size"], &whole(1, OwnColours::MOST as i128));
                let size = size.ok_or_else(|| tools::WrongSetting { id: "size".into() })?;
                Ok(Done::asked(Request::ResizePalette(size)))
            },
        ),
    ),
    command(
        "reset-palette",
        "Usual own colours",
        &["Reset Palette"],
        &[],
        always,
        ask_for!(Request::Set("palette", OwnColours::default().write())),
    ),
    command(
        "choose-colours",
        "Use another colour file",
        &["Select ldconfig.ldr"],
        &[],
        always,
        ask_for!(Request::ChooseColours),
    ),
    command(
        "usual-colours",
        "Use the official colours",
        &["Download ldconfig.ldr"],
        &[],
        always,
        ask_for!(Request::UsualColours),
    ),
    command(
        "project-folder",
        "Work in a folder of this device",
        &["Authoring folder"],
        &[],
        always,
        ask_for!(Request::ChooseFolder(Layer::Project)),
    ),
    command(
        "unofficial-folder",
        "Choose the folder of the unofficial library",
        &["Unofficial folder"],
        &[],
        always,
        ask_for!(Request::ChooseFolder(Layer::Unofficial)),
    ),
    command(
        "official-folder",
        "Choose the folder of the official library",
        &["LDraw folder"],
        &[],
        always,
        ask_for!(Request::ChooseFolder(Layer::Official)),
    ),
    command(
        "usual-libraries",
        "Use the usual libraries again",
        &[],
        &[],
        always,
        ask_for!(Request::UsualFolder(Layer::Official)),
    ),
    command("keep-library", "Keep the whole library on this device", &[], &[], always, ask_for!(Request::KeepLibrary)),
    command(
        "second-window",
        "Second window",
        &["Open Text Editor Window"],
        &[],
        has_part,
        ask_for!(Request::SecondWindow),
    ),
];

fn in_project(editor: &Editor) -> impl Iterator<Item = PartId> {
    let changed = editor.parts().iter().filter(|part| part.is_changed() && !part.is_untouched());
    changed.filter(|part| part.home().layer == Layer::Project).map(Part::id)
}

fn project_name(setup: &Setup) -> Result<String, Problem> {
    let name = setup["name"].trim();
    crate::check_name(name)?;
    // These are the folders inside of a project.
    if ["parts", "s", "p", "48", "8"].contains(&&*name.to_ascii_lowercase()) {
        return Err(crate::WrongName::NotAllowed(name.to_owned()).into());
    }
    Ok(name.to_owned())
}

fn step(editor: &mut Editor, by: usize) -> Done {
    let count = editor.parts().len();
    if let Some(at) = editor.parts().iter().position(|part| Some(part.id()) == editor.part().map(Part::id)) {
        let next = editor.parts()[(at + by) % count].id();
        editor.show(next);
    }
    Done::default()
}

fn move_shown(editor: &mut Editor, to: fn(usize) -> usize) -> Done {
    let shown = editor.part().map(Part::id);
    let at = editor.parts().iter().position(|part| Some(part.id()) == shown);
    if let (Some(shown), Some(at)) = (shown, at) {
        editor.move_part(shown, to(at));
    }
    Done::default()
}

fn subfile(editor: &mut Editor, _: &mut Viewing, setup: &Setup) -> Result<Done, Problem> {
    let (home, kind) = (read_home(setup)?, read_kind(setup)?);
    let part = editor.part().ok_or(Problem::NoPart)?;
    let id = part.id();
    let extracted = extract(part.document(), &part.selection().lines, &editor.author, kind, home.name());
    let extracted = extracted.ok_or(Problem::NothingSelected)?;
    editor.create(home, extracted.document)?;
    if setup["cut"] == "true" {
        editor.edit_part(id, &extracted.edit, Step::New)?;
    }
    Ok(Done::default())
}

/// Every file of a block is opened or gets its new content, but nothing is saved.
fn compile_subfiles(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let (id, layer) = (part.id(), part.home().layer);
    let layer = if layer == Layer::Official { Layer::Project } else { layer };
    let (files, wrong) = spread(part.document());
    if files.is_empty() && wrong.is_empty() {
        return Err(Problem::Nothing("block of a subfile"));
    }
    let count = files.len();
    for (path, document) in files {
        let path = if layer == Layer::Beside { path.rsplit('/').next().unwrap_or(&path).to_owned() } else { path };
        let home = Home { layer, path };
        let file = home.key();
        let open = editor.parts().iter().find(|part| part.file() == Some(&file)).map(Part::id);
        let known = editor.library().document(&file).cloned();
        match (open, known) {
            (Some(open), _) => editor.replace(open, &document)?,
            (None, Some(known)) => {
                let open = editor.add(home, true, known);
                editor.replace(open, &document)?;
            }
            (None, None) => drop(editor.add(home, false, document.clone())),
        }
        editor.update_library(|library| library.insert(file, document));
    }
    editor.show(id);
    let wrong = match &wrong[..] {
        [] => String::new(),
        lines => format!(
            ". The blocks in these lines can't be read: {}",
            lines.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
        ),
    };
    Ok(Done::said(format!("{count} subfile{} updated, not saved yet{wrong}", if count == 1 { "" } else { "s" })))
}
