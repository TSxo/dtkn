//! `dtkn export`, `dtkn resolve`, and `dtkn list`.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::support::{dir, dtkn, dtkn_in, fixture, paper_and_ink, stderr, stdout, text};

#[test]
fn exports_css_for_a_chosen_context() {
    let resolver = fixture("tokens.resolver.json");

    let light = dtkn(&["export", text(&resolver), "--format", "css"]);

    let dark = dtkn(&[
        "export",
        text(&resolver),
        "-f",
        "css",
        "-i",
        "theme=dark",
        "--selector",
        "[data-theme=dark]",
    ]);

    let (light, dark) = (stdout(&light), stdout(&dark));
    assert!(light.starts_with(":root {\n"), "{light}");

    assert!(
        light.contains("  --surface: var(--palette-white);\n"),
        "{light}"
    );

    assert!(dark.starts_with("[data-theme=dark] {\n"), "{dark}");

    assert!(
        dark.contains("  --surface: var(--palette-gray-900);\n"),
        "{dark}"
    );
}

#[test]
fn resolves_to_a_document_with_the_same_values() {
    let base = fixture("base.json");

    let resolved = dtkn(&["resolve", text(&base)]);

    let original = dtkn::parse(&fs::read_to_string(&base).expect("base.json is readable"))
        .expect("base.json is valid");

    let reread = dtkn::parse(&stdout(&resolved)).expect("the resolved document is valid");

    let values = |group: &dtkn::Group| -> Vec<(String, dtkn::Value)> {
        group
            .tokens()
            .into_iter()
            .map(|(path, token)| (path, token.value.clone()))
            .collect()
    };

    assert_eq!(values(&reread), values(&original));
}

#[test]
fn refuses_inputs_for_a_token_document() {
    let base = fixture("base.json");

    let refused = dtkn(&["list", text(&base), "--input", "theme=dark"]);

    assert_eq!(refused.status.code(), Some(2));
    assert!(stderr(&refused).contains("this is a token document"));
}

#[test]
fn never_exports_over_a_file_it_reads() {
    let dir = dir("export-over-a-source");

    for name in [
        "base.json",
        "light.json",
        "dark.json",
        "tokens.resolver.json",
    ] {
        fs::copy(fixture(name), dir.join(name)).expect("the fixture can be copied");
    }

    for (file, output) in [
        ("base.json", "base.json"),
        ("base.json", "./base.json"),
        ("base.json", "missing/../base.json"),
        ("tokens.resolver.json", "dark.json"),
    ] {
        let refused = dtkn_in(&dir, &["export", file, "-f", "dtcg", "-o", output]);

        assert_eq!(refused.status.code(), Some(2), "{output}");

        assert_eq!(
            stderr(&refused),
            format!("{output}: this output would replace a file that dtkn reads\n")
        );

        let name = Path::new(output).file_name().expect("the output is a file");

        assert_eq!(
            fs::read(dir.join(name)).unwrap(),
            fs::read(fixture(text(Path::new(name)))).unwrap()
        );
    }

    let written = dtkn_in(&dir, &["export", "base.json", "-f", "css", "-o", "out.css"]);
    let printed = dtkn_in(&dir, &["export", "base.json", "-f", "css"]);

    assert!(written.status.success(), "{}", stderr(&written));

    assert_eq!(
        fs::read_to_string(dir.join("out.css")).unwrap(),
        stdout(&printed)
    );
}

#[test]
fn lists_each_token_with_the_ones_it_refers_to() {
    let listed = dtkn(&["list", text(&fixture("base.json"))]);
    let lines = stdout(&listed);

    let line = |path: &str| {
        lines
            .lines()
            .find(|line| line.starts_with(path))
            .unwrap_or_else(|| panic!("{path} is not in\n{lines}"))
    };

    assert_eq!(lines.lines().count(), 11);

    assert_eq!(
        line("space.small"),
        r#"space.small         dimension   {"value":4,"unit":"px"}"#
    );

    assert!(line("font.title").ends_with("  from {font.heading}"));

    assert!(
        line("elevation.raised")
            .ends_with("  from {palette.gray.900} at /color, {space.small} at /offsetY")
    );
}

#[test]
fn refuses_an_empty_selector_and_a_prefix_with_hyphens() {
    let base = fixture("base.json");

    for (option, message) in [
        ("--selector=", "the selector is empty\n"),
        (
            "--prefix=--ds",
            "the prefix \"--ds\" is empty or starts with a hyphen; write it as in \"ds\", which \
             gives --ds-color-text\n",
        ),
    ] {
        let refused = dtkn(&["export", text(&base), "-f", "css", option]);

        assert_eq!(refused.status.code(), Some(2));
        assert_eq!(stderr(&refused), message);
    }
}

/// `head` closes the pipe once it has enough. Here, it is closed from the
/// start.
#[test]
fn stops_quietly_when_its_output_is_closed() {
    let project = paper_and_ink("closed", "format = \"css\"\n");
    let base = fixture("base.json");
    let invalid = fixture("invalid.json");

    for args in [
        &["build"][..],
        &["init", "new"],
        &["check", text(&base), text(&base)],
        &["check", text(&invalid)],
    ] {
        let (reader, writer) = std::io::pipe().expect("a pipe can be made");
        let errors = writer.try_clone().expect("the pipe can be shared");
        drop(reader);

        let status = Command::new(env!("CARGO_BIN_EXE_dtkn"))
            .args(args)
            .current_dir(&project)
            .stdout(writer)
            .stderr(errors)
            .status()
            .expect("dtkn runs");

        let expected = i32::from(args.contains(&text(&invalid)));
        assert_eq!(status.code(), Some(expected), "{args:?}");
    }

    assert!(project.join("out").exists(), "the output is still written");
}

#[test]
fn refuses_options_a_format_does_not_take() {
    let base = fixture("base.json");

    let refused = dtkn(&[
        "export",
        text(&base),
        "-f",
        "tailwind",
        "--selector",
        ".dark",
    ]);

    assert_eq!(refused.status.code(), Some(2));

    assert!(
        stderr(&refused).contains("only for CSS"),
        "{}",
        stderr(&refused)
    );
}
