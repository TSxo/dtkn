//! Helpers for running `dtkn` and reading what it prints.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A file in `tests/fixtures`.
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Run `dtkn` with `args`.
pub fn dtkn(args: &[&str]) -> Output {
    dtkn_in(Path::new("."), args)
}

/// Run `dtkn` with `args` in `dir`.
pub fn dtkn_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dtkn"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("dtkn runs")
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("output is UTF-8")
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("errors are UTF-8")
}

pub fn text(path: &Path) -> &str {
    path.to_str().expect("fixture paths are UTF-8")
}

/// A project with a `theme` modifier whose contexts are `paper` and `ink`, and
/// one output with the settings in `output`.
pub fn paper_and_ink(name: &str, output: &str) -> PathBuf {
    let project = dir(name);

    let theme = |lightness: f64, gap: f64| {
        format!(
            r#"{{
  "color": {{ "text": {{ "$type": "color", "$value": {{ "colorSpace": "oklch", "components": [{lightness}, 0, 0] }} }} }},
  "gap": {{ "$type": "number", "$value": {gap} }}
}}"#
        )
    };

    let files = [
        ("paper.json", theme(0.2, 1.0)),
        ("ink.json", theme(0.9, 2.0)),
        (
            "tokens.resolver.json",
            r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "modifier", "name": "theme", "default": "paper",
      "contexts": { "paper": [{ "$ref": "paper.json" }], "ink": [{ "$ref": "ink.json" }] } }
  ]
}"#
            .to_owned(),
        ),
        (
            "dtkn.toml",
            format!("source = \"tokens.resolver.json\"\n\n[[outputs]]\npath = \"out\"\n{output}"),
        ),
    ];

    for (name, contents) in files {
        fs::write(project.join(name), contents).expect("the file can be written");
    }

    project
}

/// An empty directory for a test.
pub fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the directory can be made");

    dir
}

/// A file in the repository's `examples` directory.
pub fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}
