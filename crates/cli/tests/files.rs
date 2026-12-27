//! The program itself with files on the disk: a small library and a part of somebody.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

const FAULTY: &str = "0 Faulty\n0 Name: a.dat\n2 4 0 0 0 1 0 0\n2 7 0 0 0 5 0 0\n";

/// A folder that is gone after the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = Self(std::env::temp_dir().join(format!("cli-{name}-{}", std::process::id())));
        for (file, text) in [
            ("library/LDConfig.ldr", "0 !COLOUR Red CODE 4 VALUE #FF0000 EDGE #000000"),
            ("library/parts/a.dat", FAULTY),
            ("own/b.dat", FAULTY),
        ] {
            let path = folder.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        folder
    }

    /// What the program answers, and whether it did what was asked.
    fn run(&self, words: &[&str]) -> (Value, bool) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cli"));
        let output = command.current_dir(&self.0).args(words).args(["--library", "library"]).output().unwrap();
        (serde_json::from_slice(&output.stdout).unwrap(), output.status.success())
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn files_of_the_library_are_never_changed() {
    let folder = Folder::new("library");
    for words in [&["fix", "library/parts/a.dat"][..], &["fix", "library/parts/a.dat", "EdgeColour"]] {
        let (answer, is_done) = folder.run(words);
        assert!(!is_done && answer["error"].as_str().unwrap().contains("can't be changed"), "{answer}");
    }
    assert_eq!(folder.text("library/parts/a.dat"), FAULTY);
    let (answer, is_done) = folder.run(&["fix", "own/b.dat", "EdgeColour", "MissingFile"]);
    assert!(is_done && answer["changed"] == true && answer["fixed"] == 1, "{answer}");
    assert!(folder.text("own/b.dat").contains("2 24 0 0 0 1 0 0"));
}

#[test]
fn everything_is_answered() {
    let folder = Folder::new("answers");
    #[cfg(unix)]
    std::os::unix::fs::symlink("..", folder.0.join("own/around")).unwrap();
    let (answer, is_done) = folder.run(&["check", "own"]);
    assert!(is_done && answer["parts"] == 1, "{answer}");
    for words in [
        &["run", "fix-all", "own/b.dat", "colour=4"][..],
        &["picture", "own/b.dat", "b.png", "--size", "1e9"],
        &["picture", "own/b.dat", "b.png", "--size", "NaN"],
        &["check", "gone"],
    ] {
        let (answer, is_done) = folder.run(words);
        assert!(!is_done && answer["error"].is_string(), "{answer}");
    }
    assert_eq!(folder.text("own/b.dat"), FAULTY);
}
