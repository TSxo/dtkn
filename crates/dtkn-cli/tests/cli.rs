//! Run the `dtkn` binary on the documents in `tests/fixtures`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A file in `tests/fixtures`.
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A file in `templates`, which `dtkn init` writes.
fn template(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("templates")
        .join(name)
}

/// Run `dtkn` with `args`.
fn dtkn(args: &[&str]) -> Output {
    dtkn_in(Path::new("."), args)
}

/// Run `dtkn` with `args` in `dir`.
fn dtkn_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dtkn"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("dtkn runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("output is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("errors are UTF-8")
}

fn text(path: &Path) -> &str {
    path.to_str().expect("fixture paths are UTF-8")
}

#[test]
fn checks_documents_and_reports_every_problem() {
    let (valid, resolver, invalid) = (
        fixture("base.json"),
        fixture("tokens.resolver.json"),
        fixture("invalid.json"),
    );

    let passed = dtkn(&["check", text(&valid), text(&resolver)]);
    let failed = dtkn(&["check", text(&valid), text(&invalid)]);

    assert!(passed.status.success(), "{}", stderr(&passed));
    assert_eq!(stdout(&passed).lines().count(), 2);

    let problems = stderr(&failed);
    assert_eq!(failed.status.code(), Some(1));

    assert!(
        problems.contains("invalid.json:2:3: size: has no $type"),
        "{problems}"
    );

    assert!(
        problems.contains("invalid.json:3:34: gap: refers to missing"),
        "{problems}"
    );

    assert!(
        problems.ends_with("1 of 2 documents have problems\n"),
        "{problems}"
    );
}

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
fn builds_the_outputs_a_configuration_names() {
    let project = dir("build");

    let config = project.join("dtkn.toml");
    let resolver = fixture("tokens.resolver.json");

    fs::write(
        &config,
        format!(
            "source = {resolver:?}\n\n\
             [[outputs]]\npath = \"out/light.css\"\nformat = \"css\"\n\n\
             [[outputs]]\npath = \"out/dark.css\"\nformat = \"css\"\n\
             selector = \"[data-theme=dark]\"\ninputs = {{ theme = \"dark\" }}\n\n\
             [[outputs]]\npath = \"out/tokens.json\"\nformat = \"json\"\n\n\
             [[outputs]]\npath = \"out/tokens.ts\"\nformat = \"ts\"\n\n\
             [[outputs]]\npath = \"out/theme.css\"\nformat = \"tailwind\"\n\
             namespaces = {{ color = \"color\", spacing = \"space\" }}\n"
        ),
    )
    .expect("the configuration can be written");

    let config = text(&config);

    let built = dtkn(&["build", "--config", config]);
    let current = dtkn(&["build", "--config", config, "--check"]);
    fs::write(project.join("out/dark.css"), "").expect("an output can be changed");
    let stale = dtkn(&["build", "--config", config, "--check"]);

    assert!(built.status.success(), "{}", stderr(&built));
    assert_eq!(stdout(&built).lines().count(), 5);
    let theme = fs::read_to_string(project.join("out/theme.css")).expect("the theme is written");
    assert!(theme.contains("  --spacing-small: 4px;\n"), "{theme}");
    assert!(current.status.success(), "{}", stderr(&current));
    assert_eq!(stale.status.code(), Some(1));
    assert!(stderr(&stale).contains("dark.css"));
}

/// A project with a `theme` modifier whose contexts are `paper` and `ink`, and
/// one output with the settings in `output`.
fn paper_and_ink(name: &str, output: &str) -> PathBuf {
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

#[test]
fn builds_a_light_and_a_dark_theme_in_one_file() {
    let project = paper_and_ink(
        "light-dark",
        "format = \"css\"\ninclude = [\"color\"]\n\
         inputs = { theme = { light = \"paper\", dark = \"ink\" } }\n",
    );

    let built = dtkn_in(&project, &["build"]);

    assert!(built.status.success(), "{}", stderr(&built));

    assert_eq!(
        fs::read_to_string(project.join("out")).expect("the output is written"),
        ":root {\n  --color-text: light-dark(oklch(0.2 0 0), oklch(0.9 0 0));\n}\n"
    );
}

#[test]
fn refuses_light_and_dark_contexts_it_cannot_write() {
    let pair = "inputs = { theme = { light = \"paper\", dark = \"ink\" } }\n";

    let cases = [
        // The gap differs too.
        (
            format!("format = \"css\"\n{pair}"),
            1,
            "out: gap differs between light and dark in something other than color",
        ),
        (
            format!("format = \"json\"\n{pair}"),
            2,
            "only CSS and Tailwind can have a light and a dark context in one file",
        ),
        (
            "format = \"css\"\ninputs = { theme = { light = \"paper\" } }\n".to_owned(),
            2,
            "missing field `dark`",
        ),
        (
            "format = \"css\"\ninputs = { theme = [\"paper\", \"ink\"] }\n".to_owned(),
            2,
            "expected the name of a context, or a table with light and dark",
        ),
    ];

    for (index, (output, code, message)) in cases.into_iter().enumerate() {
        let project = paper_and_ink(&format!("light-dark-refused-{index}"), &output);

        let refused = dtkn_in(&project, &["build"]);

        assert_eq!(refused.status.code(), Some(code), "{}", stderr(&refused));
        assert!(stderr(&refused).contains(message), "{}", stderr(&refused));
        assert!(!project.join("out").exists(), "nothing is written");
    }
}

#[test]
fn builds_nothing_if_one_output_has_a_problem() {
    let project = paper_and_ink(
        "one-problem",
        "format = \"css\"\n\n[[outputs]]\npath = \"both\"\nformat = \"css\"\n\
         inputs = { theme = { light = \"paper\", dark = \"ink\" } }\n",
    );

    let refused = dtkn_in(&project, &["build"]);

    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(stdout(&refused), "");

    assert_eq!(
        stderr(&refused),
        "both: gap differs between light and dark in something other than color, which \
         light-dark() cannot write\n"
    );

    assert!(!project.join("out").exists(), "nothing is written");
}

#[test]
fn refuses_two_outputs_with_the_same_path() {
    let project = paper_and_ink(
        "same-path",
        "format = \"css\"\n\n[[outputs]]\npath = \"out\"\nformat = \"json\"\n",
    );

    let refused = dtkn_in(&project, &["build"]);

    assert_eq!(refused.status.code(), Some(2));

    assert_eq!(
        stderr(&refused),
        "dtkn.toml: out: two outputs have this path\n"
    );

    // The same path can be written in several ways.
    let project = paper_and_ink(
        "same-path-again",
        "format = \"css\"\n\n[[outputs]]\npath = \"./a/../out\"\nformat = \"json\"\n",
    );

    let refused = dtkn_in(&project, &["build"]);

    assert_eq!(refused.status.code(), Some(2));

    assert_eq!(
        stderr(&refused),
        "dtkn.toml: ./a/../out: two outputs have this path\n"
    );
}

#[test]
fn never_builds_over_a_file_it_reads() {
    let dir = dir("over-a-source");
    let tokens = r#"{ "n": { "$type": "number", "$value": 1 } }"#;

    let resolver = r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "set", "name": "base", "sources": [{ "$ref": "base.json" }] },
    { "type": "modifier", "name": "theme", "default": "light",
      "contexts": { "light": [], "dark": [{ "$ref": "dark.json" }] } }
  ]
}"#;

    fs::write(dir.join("base.json"), tokens).expect("the tokens can be written");
    fs::write(dir.join("tokens.resolver.json"), resolver).expect("the resolver can be written");

    fs::write(dir.join("dark.json"), tokens).expect("the tokens can be written");

    for (source, path) in [
        ("base.json", "./base.json"),
        ("base.json", "dtkn.toml"),
        ("tokens.resolver.json", "tokens.resolver.json"),
        ("tokens.resolver.json", "base.json"),
        // The output uses the light theme, so this file is not read.
        ("tokens.resolver.json", "dark.json"),
    ] {
        let config =
            format!("source = \"{source}\"\n\n[[outputs]]\npath = \"{path}\"\nformat = \"dtcg\"\n");

        fs::write(dir.join("dtkn.toml"), &config).expect("the configuration can be written");

        let refused = dtkn_in(&dir, &["build"]);

        assert_eq!(refused.status.code(), Some(2));

        assert_eq!(
            stderr(&refused),
            format!("{path}: this output would replace a file that dtkn reads\n")
        );

        assert_eq!(fs::read_to_string(dir.join("dtkn.toml")).ok(), Some(config));
    }

    assert_eq!(
        fs::read_to_string(dir.join("base.json")).ok().as_deref(),
        Some(tokens)
    );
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
        ("tokens.resolver.json", "dark.json"),
    ] {
        let refused = dtkn_in(&dir, &["export", file, "-f", "dtcg", "-o", output]);

        assert_eq!(refused.status.code(), Some(2), "{output}");

        assert_eq!(
            stderr(&refused),
            format!("{output}: this output would replace a file that dtkn reads\n")
        );

        assert_eq!(
            fs::read(dir.join(output)).unwrap(),
            fs::read(fixture(output)).unwrap()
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
fn starts_a_project_from_a_resolver_without_a_default() {
    let dir = dir("no-default");

    fs::write(
        dir.join("tokens.resolver.json"),
        r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "modifier", "name": "my theme", "contexts": {
      "light": [{ "space": { "gap": { "$type": "dimension", "$value": { "value": 1, "unit": "px" } } } }],
      "dark": [{ "space": { "gap": { "$type": "dimension", "$value": { "value": 2, "unit": "px" } } } }]
    } }
  ]
}"#,
    )
    .expect("the resolver can be written");

    let started = dtkn_in(
        &dir,
        &[
            "init",
            "--source",
            "tokens.resolver.json",
            "--format",
            "css,tailwind",
        ],
    );

    let built = dtkn_in(&dir, &["build"]);

    assert_eq!(stderr(&started), "");
    assert_eq!(stderr(&built), "");

    assert_eq!(
        stdout(&built),
        "wrote build/tokens.css\nwrote build/theme.css\n"
    );
}

#[test]
fn names_the_output_that_chooses_a_missing_context() {
    let project = paper_and_ink(
        "missing-context",
        "format = \"css\"\ninputs = { theme = \"pink\" }\n",
    );

    let refused = dtkn_in(&project, &["build"]);

    assert_eq!(refused.status.code(), Some(1));

    assert_eq!(
        stderr(&refused),
        "out with theme=pink:\ntokens.resolver.json: modifiers.theme: has no context pink\n"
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

#[test]
fn reads_files_with_a_byte_order_mark() {
    let dir = dir("byte-order-mark");

    let resolver = r#"{
  "version": "2025.10",
  "resolutionOrder": [{ "type": "set", "name": "base", "sources": [{ "$ref": "base.json" }] }]
}"#;

    for (name, contents) in [
        (
            "base.json",
            r#"{ "n": { "$type": "number", "$value": true } }"#,
        ),
        ("tokens.resolver.json", resolver),
    ] {
        fs::write(dir.join(name), format!("\u{feff}{contents}")).expect("it can be written");
    }

    let checked = dtkn_in(&dir, &["check", "tokens.resolver.json"]);

    assert_eq!(
        stderr(&checked),
        "base.json:1:29: n: invalid type: boolean `true`, expected a number\n\
         1 of 1 documents have problems\n"
    );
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

#[test]
fn names_the_line_in_a_file_a_resolver_loads() {
    let project = dir("placed");
    fs::create_dir(project.join("themes")).expect("the directory can be made");

    let resolver = project.join("tokens.resolver.json");

    fs::write(
        &resolver,
        r##"{
  "version": "2025.10",
  "sets": { "base": { "sources": [{ "$ref": "themes/dark.json" }] } },
  "resolutionOrder": [{ "$ref": "#/sets/base" }]
}"##,
    )
    .expect("the resolver can be written");

    fs::write(
        project.join("themes/dark.json"),
        "{\n  \"surface\": { \"$type\": \"color\", \"$value\": \"{ink}\" }\n}\n",
    )
    .expect("the tokens can be written");

    let failed = dtkn(&["check", text(&resolver)]);

    let dark = project.join("themes/dark.json");

    let expected = format!(
        "{}:2:34: surface: refers to ink, which is not a token",
        dark.display()
    );

    assert!(stderr(&failed).contains(&expected), "{}", stderr(&failed));
}

#[test]
fn migrates_a_document_from_an_earlier_draft() {
    let dir = dir("migrate");
    let (earlier, migrated) = (fixture("earlier.json"), dir.join("migrated.json"));

    let strict = dtkn(&["check", text(&earlier)]);
    let migrate = dtkn(&["migrate", text(&earlier), "--output", text(&migrated)]);
    let checked = dtkn(&["check", text(&migrated)]);
    let again = dtkn(&["migrate", text(&migrated), "--write"]);

    assert_eq!(strict.status.code(), Some(1));
    assert!(stderr(&strict).contains("earlier.json:4:14: color.old: invalid type"));
    assert!(migrate.status.success(), "{}", stderr(&migrate));

    assert_eq!(
        stderr(&migrate).lines().collect::<Vec<_>>(),
        [
            format!(
                "{}:4:14: color.old: rewrote \"#0066ff\" from an earlier draft",
                text(&earlier)
            ),
            format!(
                "{}:7:47: space.small: rewrote \"4px\" from an earlier draft",
                text(&earlier)
            ),
            format!("wrote {} with 2 changes", text(&migrated)),
        ]
    );

    assert!(checked.status.success(), "{}", stderr(&checked));

    assert!(
        stderr(&again).ends_with("needs no change\n"),
        "{}",
        stderr(&again)
    );
}

#[test]
fn reports_lints_and_upgrades_for_other_tools() {
    let earlier = fixture("earlier.json");

    let json = dtkn(&[
        "check",
        "--upgrade",
        "--lint",
        "--format",
        "json",
        text(&earlier),
    ]);

    let denied = dtkn(&[
        "check",
        "--upgrade",
        "--lint",
        "--deny-warnings",
        text(&earlier),
    ]);

    let github = dtkn(&[
        "check",
        "--format",
        "github",
        text(&fixture("invalid.json")),
    ]);

    let found: serde_json::Value = serde_json::from_str(&stdout(&json)).expect("JSON");

    let codes: Vec<(&str, &str)> = found
        .as_array()
        .expect("an array")
        .iter()
        .map(|diagnostic| {
            (
                diagnostic["severity"].as_str().unwrap_or_default(),
                diagnostic["code"].as_str().unwrap_or_default(),
            )
        })
        .collect();

    assert!(json.status.success(), "{}", stderr(&json));

    assert_eq!(
        codes,
        [
            ("note", "earlier-draft"),
            ("note", "earlier-draft"),
            ("warning", "deprecated-reference"),
            ("warning", "empty-group"),
        ]
    );

    assert_eq!(found[2]["line"], 5);
    assert_eq!(denied.status.code(), Some(1));
    assert!(stderr(&denied).contains("warning: "), "{}", stderr(&denied));
    assert_eq!(github.status.code(), Some(1));

    assert!(
        stdout(&github).contains("line=2,col=3,title=dtkn::size: has no $type"),
        "{}",
        stdout(&github)
    );
}

/// An empty directory for a test.
fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the directory can be made");

    dir
}

#[test]
fn places_problems_left_after_migrating_where_they_can_be_fixed() {
    let dir = dir("migrate-places");
    let (compact, resolver) = (dir.join("compact.json"), fixture("tokens.resolver.json"));
    let repeated = dir.join("repeated.json");

    fs::write(
        &compact,
        r#"{"a":{"$type":"number","$value":1},"b":{"$value":"{gone}"}}"#,
    )
    .expect("the document can be written");

    fs::write(
        &repeated,
        "{\n  \"s\": { \"$type\": \"number\", \"$value\": 1 },\n  \"s\": { \"$type\": \"number\", \"$value\": 2 }\n}\n",
    )
    .expect("the document can be written");

    let unchanged = dtkn(&["migrate", text(&compact), "--write"]);
    let printed = dtkn(&["migrate", text(&compact)]);
    let refused = dtkn(&["migrate", text(&resolver)]);
    let duplicated = dtkn(&["migrate", text(&repeated)]);

    let expected = format!("{}:1:41: b: refers to gone", text(&compact));

    assert!(
        stderr(&unchanged).contains(&expected),
        "{}",
        stderr(&unchanged)
    );

    assert!(stderr(&printed).contains(&expected), "{}", stderr(&printed));
    assert_eq!(refused.status.code(), Some(2));

    assert!(
        stderr(&refused).contains("is a resolver document"),
        "{}",
        stderr(&refused)
    );

    assert!(
        stderr(&duplicated).starts_with(&format!(
            "warning: {}:2:3: s: this key is written again later",
            text(&repeated)
        )),
        "{}",
        stderr(&duplicated)
    );
}

#[test]
fn reports_warnings_for_every_context_before_errors_in_one() {
    let dir = dir("check-order");

    let files = [
        (
            "base.json",
            r#"{ "n": { "$type": "number", "$value": 1 }, "unused": {} }"#,
        ),
        ("light.json", r#"{ "x": { "$value": "{n}" } }"#),
        ("dark.json", r#"{ "x": { "$value": "{gone}" } }"#),
        (
            "tokens.resolver.json",
            r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "set", "name": "base", "sources": [{ "$ref": "base.json" }] },
    { "type": "modifier", "name": "theme", "default": "light",
      "contexts": { "light": [{ "$ref": "light.json" }], "dark": [{ "$ref": "dark.json" }] } }
  ]
}"#,
        ),
    ];

    for (name, contents) in files {
        fs::write(dir.join(name), contents).expect("the document can be written");
    }

    let checked = dtkn(&["check", "--lint", text(&dir.join("tokens.resolver.json"))]);

    let lines: Vec<String> = stderr(&checked).lines().map(str::to_owned).collect();
    assert_eq!(checked.status.code(), Some(1));

    assert!(
        lines[0].starts_with("warning: ") && lines[0].ends_with("[empty-group]"),
        "{lines:?}"
    );

    assert_eq!(lines[1], "with theme=dark:");

    assert!(
        lines[2].ends_with("dark.json:1:10: x: refers to gone, which is not a token"),
        "{lines:?}"
    );
}

#[test]
fn reports_an_error_once_with_only_the_contexts_it_depends_on() {
    let dir = dir("errors-once");
    let path = dir.join("tokens.resolver.json");

    let resolver = r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "set", "name": "base", "sources": [{ "a": { "$value": "{gone}" } }] },
    { "type": "modifier", "name": "theme",
      "contexts": { "light": [], "dark": [{ "b": { "$value": "{lost}" } }] } },
    { "type": "modifier", "name": "size", "contexts": { "small": [], "large": [] } }
  ]
}"#;

    fs::write(&path, resolver).expect("the document can be written");

    let checked = dtkn(&["check", text(&path)]);
    let name = text(&path);

    assert_eq!(
        stderr(&checked),
        format!(
            "{name}:4:59: a: refers to gone, which is not a token\n\
             with theme=dark:\n\
             {name}:6:52: b: refers to lost, which is not a token\n\
             1 of 1 documents have problems\n"
        )
    );
}

#[test]
fn checks_named_files_with_the_settings_of_a_named_configuration() {
    let dir = dir("named-configuration");

    fs::write(
        dir.join("old.json"),
        r#"{ "gap": { "$type": "dimension", "$value": "4px" }, "empty": {} }"#,
    )
    .expect("the tokens can be written");

    fs::write(
        dir.join("dtkn.toml"),
        "source = \"other.json\"\nupgrade = true\n[lint.rules]\nempty-group = \"warn\"\n",
    )
    .expect("the configuration can be written");

    let plain = dtkn_in(&dir, &["check", "old.json"]);
    let configured = dtkn_in(&dir, &["check", "old.json", "--config", "dtkn.toml"]);

    assert_eq!(plain.status.code(), Some(1));
    assert!(configured.status.success(), "{}", stderr(&configured));
    assert!(stderr(&configured).contains("[earlier-draft]"));
    assert!(stderr(&configured).contains("[empty-group]"));
}

#[test]
fn sets_lint_levels_on_the_command_line_with_the_last_level_given_winning() {
    let earlier = fixture("earlier.json");
    let earlier = text(&earlier);

    let denied = dtkn(&[
        "check",
        "--upgrade",
        "--deny",
        "deprecated-reference",
        earlier,
    ]);

    let allowed = dtkn(&[
        "check",
        "--upgrade",
        "--deny",
        "deprecated-reference",
        "--allow",
        "deprecated-reference",
        "--allow",
        "empty-group",
        earlier,
    ]);

    let json = dtkn(&[
        "check",
        "--upgrade",
        "--allow",
        "deprecated-reference",
        "--deny",
        "deprecated-reference",
        "--format",
        "json",
        earlier,
    ]);

    let misspelled = dtkn(&["check", "--deny", "duplicate_key", earlier]);

    let lines = stderr(&denied);
    assert_eq!(denied.status.code(), Some(1));

    assert!(
        lines.lines().any(|line| !line.starts_with("warning: ")
            && line.ends_with("which is deprecated: use color.brand [deprecated-reference]")),
        "{lines}"
    );

    assert!(lines.contains("warning: "), "{lines}");
    assert!(allowed.status.success(), "{}", stderr(&allowed));

    assert!(
        !stderr(&allowed).contains("warning"),
        "{}",
        stderr(&allowed)
    );

    let found: serde_json::Value = serde_json::from_str(&stdout(&json)).expect("JSON");
    assert_eq!(json.status.code(), Some(1));
    assert_eq!(found[2]["severity"], "error");
    assert_eq!(found[2]["code"], "deprecated-reference");
    assert_eq!(found[3]["severity"], "warning");
    assert_eq!(misspelled.status.code(), Some(2));

    assert!(
        stderr(&misspelled).contains("unknown rule duplicate_key; did you mean duplicate-key?"),
        "{}",
        stderr(&misspelled)
    );
}

#[test]
fn lints_with_the_levels_a_configuration_sets() {
    let project = dir("lint-config");
    fs::copy(fixture("earlier.json"), project.join("tokens.json")).expect("copies");

    fs::write(
        project.join("dtkn.toml"),
        "source = \"tokens.json\"\nupgrade = true\n\n\
         [[outputs]]\npath = \"out/tokens.css\"\nformat = \"css\"\n\n\
         [lint.rules]\ndeprecated-reference = \"deny\"\nempty-group = \"allow\"\n",
    )
    .expect("the configuration can be written");

    let config = project.join("dtkn.toml");

    let checked = dtkn_in(&project, &["check"]);
    let warned = dtkn_in(&project, &["check", "--warn", "deprecated-reference"]);

    let named = dtkn(&[
        "check",
        "--upgrade",
        "--config",
        text(&config),
        text(&project.join("tokens.json")),
    ]);

    let built = dtkn_in(&project, &["build"]);

    for denied in [&checked, &named] {
        let lines = stderr(denied);
        assert_eq!(denied.status.code(), Some(1), "{lines}");
        assert!(lines.contains("[deprecated-reference]"), "{lines}");
        assert!(!lines.contains("empty-group"), "{lines}");
    }

    assert!(warned.status.success(), "{}", stderr(&warned));

    assert!(
        stderr(&warned).contains("warning: tokens.json:5:15"),
        "{}",
        stderr(&warned)
    );

    assert_eq!(built.status.code(), Some(1));

    assert!(
        stderr(&built).contains("[deprecated-reference]"),
        "{}",
        stderr(&built)
    );

    assert!(!project.join("out").exists(), "nothing is written");
}

#[test]
fn denies_references_to_later_tiers() {
    let project = dir("lint-tiers");

    fs::write(
        project.join("tokens.json"),
        r#"{
  "ref": { "ink": { "$value": "{sys.ink}" } },
  "sys": { "ink": { "$type": "number", "$value": 1 } }
}"#,
    )
    .expect("the document can be written");

    fs::write(
        project.join("dtkn.toml"),
        "source = \"tokens.json\"\n\n[lint]\ntiers = [\"ref\", \"sys\", \"comp\"]\n\n\
         [lint.rules]\ntier-order = \"deny\"\n",
    )
    .expect("the configuration can be written");

    let checked = dtkn_in(&project, &["check"]);

    let lines = stderr(&checked);
    assert_eq!(checked.status.code(), Some(1));

    assert!(
        lines.contains(
            "tokens.json:2:21: ref.ink: is in the ref tier but refers to sys.ink, in the later \
             sys tier [tier-order]"
        ),
        "{lines}"
    );

    assert!(
        lines.contains("the tier comp matches no token [tier-order]"),
        "{lines}"
    );
}

#[test]
fn reports_values_of_their_own_only_when_asked() {
    let project = dir("lint-raw");

    fs::write(
        project.join("tokens.json"),
        r#"{
  "ref": { "n": { "$type": "number", "$value": 1 } },
  "sys": {
    "a": { "$value": "{ref.n}" },
    "b": { "$type": "number", "$value": 2 },
    "c": { "$type": "number", "$value": 3 }
  }
}"#,
    )
    .expect("the document can be written");

    fs::write(
        project.join("dtkn.toml"),
        "source = \"tokens.json\"\n\n[lint]\ntiers = [\"ref\", \"sys\"]\n",
    )
    .expect("the configuration can be written");

    let quiet = dtkn_in(&project, &["check"]);
    let warned = dtkn_in(&project, &["check", "--warn", "raw-value"]);

    fs::write(
        project.join("dtkn.toml"),
        "source = \"tokens.json\"\n\n[lint]\ntiers = [\"ref\", \"sys\"]\n\n\
         [lint.rules]\nraw-value = { level = \"deny\", exclude = [\"sys.c\"] }\n",
    )
    .expect("the configuration can be written");

    let denied = dtkn_in(&project, &["check"]);

    assert!(quiet.status.success(), "{}", stderr(&quiet));
    assert!(!stderr(&quiet).contains("raw-value"), "{}", stderr(&quiet));
    let lines = stderr(&warned);
    assert!(warned.status.success(), "{lines}");

    assert!(
        lines.contains(
            "warning: tokens.json:5:31: sys.b: is in the sys tier but holds a value of its own, \
             not a reference to a token [raw-value]"
        ),
        "{lines}"
    );

    assert!(lines.contains("sys.c: "), "{lines}");
    let lines = stderr(&denied);
    assert_eq!(denied.status.code(), Some(1), "{lines}");
    assert!(lines.contains("sys.b: "), "{lines}");
    assert!(!lines.contains("sys.c: "), "{lines}");
}

#[test]
fn reports_unused_tokens_across_contexts_only_when_asked() {
    let dir = dir("lint-unused");

    let files = [
        (
            "ref.json",
            "{\n  \"ref\": {\n    \"black\": { \"$type\": \"number\", \"$value\": 0 },\n    \
             \"white\": { \"$type\": \"number\", \"$value\": 1 },\n    \
             \"gray\": { \"$type\": \"number\", \"$value\": 0.5 }\n  }\n}",
        ),
        (
            "light.json",
            r#"{ "sys": { "ink": { "$value": "{ref.black}" } } }"#,
        ),
        (
            "dark.json",
            r#"{ "sys": { "ink": { "$value": "{ref.white}" } } }"#,
        ),
        (
            "tokens.resolver.json",
            r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "set", "name": "ref", "sources": [{ "$ref": "ref.json" }] },
    { "type": "modifier", "name": "theme", "default": "light",
      "contexts": { "light": [{ "$ref": "light.json" }], "dark": [{ "$ref": "dark.json" }] } }
  ]
}"#,
        ),
        (
            "dtkn.toml",
            "source = \"tokens.resolver.json\"\n\n[lint]\ntiers = [\"ref\", \"sys\"]\n",
        ),
    ];

    for (name, contents) in files {
        fs::write(dir.join(name), contents).expect("the document can be written");
    }

    let quiet = dtkn_in(&dir, &["check"]);
    let warned = dtkn_in(&dir, &["check", "--warn", "unused-token"]);

    assert!(
        !stderr(&quiet).contains("unused-token"),
        "{}",
        stderr(&quiet)
    );

    let lines = stderr(&warned);
    assert!(warned.status.success(), "{lines}");

    assert_eq!(
        lines
            .lines()
            .filter(|line| line.contains("[unused-token]"))
            .collect::<Vec<_>>(),
        ["warning: ref.json:5:5: ref.gray: is not referred to by any token [unused-token]"],
        "{lines}"
    );
}

#[test]
fn warns_of_tokens_some_contexts_define_and_others_do_not() {
    let dir = dir("lint-contexts");

    let files = [
        (
            "light.json",
            "{\n  \"ink\": { \"$type\": \"number\", \"$value\": 0 },\n  \"scrim\": { \"$type\": \"number\", \"$value\": 1 }\n}",
        ),
        (
            "dark.json",
            r#"{ "ink": { "$type": "number", "$value": 1 } }"#,
        ),
        (
            "tokens.resolver.json",
            r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "modifier", "name": "theme", "default": "light",
      "contexts": { "light": [{ "$ref": "light.json" }], "dark": [{ "$ref": "dark.json" }] } }
  ]
}"#,
        ),
    ];

    for (name, contents) in files {
        fs::write(dir.join(name), contents).expect("the document can be written");
    }

    let resolver = dir.join("tokens.resolver.json");

    let checked = dtkn(&["check", "--lint", text(&resolver)]);
    let denied = dtkn(&["check", "--deny", "incomplete-context", text(&resolver)]);

    let lines = stderr(&checked);
    assert!(checked.status.success(), "{lines}");

    assert_eq!(
        lines
            .lines()
            .filter(|line| line.contains("incomplete-context"))
            .count(),
        1,
        "{lines}"
    );

    assert!(
        lines.contains(
            "light.json:3:3: scrim: is defined in the light context of theme but not in dark \
             [incomplete-context]"
        ),
        "{lines}"
    );

    assert_eq!(denied.status.code(), Some(1));
}

/// A file in the repository's `examples` directory.
fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

/// Every example project.
const EXAMPLES: &[&str] = &["basic", "themes", "tailwind", "design-system", "migrate"];

#[test]
fn keeps_the_examples_valid_and_their_outputs_current() {
    // The published package does not include the examples.
    if !example("README.md").exists() {
        return;
    }

    for name in EXAMPLES {
        let config = example(&format!("{name}/dtkn.toml"));
        let checked = dtkn(&["check", "--config", text(&config)]);
        let built = dtkn(&["build", "--config", text(&config), "--check"]);

        assert!(checked.status.success(), "{name}: {}", stderr(&checked));

        assert!(
            !stderr(&checked).contains("warning"),
            "{name}: {}",
            stderr(&checked)
        );

        assert!(
            built.status.success(),
            "{}\nrun `dtkn build --config examples/{name}/dtkn.toml`",
            stderr(&built)
        );
    }

    let migrated = dtkn(&["migrate", text(&example("migrate/tokens.json"))]);
    assert!(migrated.status.success(), "{}", stderr(&migrated));
}

/// Every lint rule must have a section and a row in the table of the guide.
#[test]
fn documents_every_lint_rule_in_the_guide() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/src/lints.md");

    // The published package does not include the guide.
    let Ok(guide) = fs::read_to_string(path) else {
        return;
    };

    for rule in dtkn::Rule::ALL {
        assert!(
            guide.contains(&format!("\n## {rule}\n")),
            "lints.md has no section for {rule}"
        );

        assert!(
            guide.contains(&format!("[`{rule}`](#{rule})")),
            "lints.md's table lacks {rule}"
        );
    }
}

/// `dtkn check --help` must name every lint rule.
#[test]
fn names_every_lint_rule_in_the_help() {
    let output = dtkn(&["check", "--help"]);
    let help = stdout(&output);

    for rule in dtkn::Rule::ALL {
        assert!(help.contains(rule.name()), "--help leaves out {rule}");
    }
}

/// `examples/basic` and `examples/themes` must be exactly what `dtkn init`
/// writes.
#[test]
fn writes_the_basic_and_themes_examples_with_init() {
    if !example("README.md").exists() {
        return;
    }

    for (name, args) in [
        ("basic", &["init"][..]),
        ("themes", &["init", "--themes"][..]),
    ] {
        let project = dir(&format!("init-{name}"));
        let written = dtkn_in(&project, args);
        assert!(written.status.success(), "{}", stderr(&written));

        let files = stdout(&written)
            .lines()
            .filter_map(|line| line.strip_prefix("wrote "))
            .map(str::to_owned)
            .collect::<Vec<_>>();

        assert!(!files.is_empty(), "{}", stdout(&written));

        for file in files {
            let wanted = fs::read_to_string(example(&format!("{name}/{file}")));
            let got = fs::read_to_string(project.join(&file)).expect("init wrote it");

            assert_eq!(
                wanted.ok().as_deref(),
                Some(got.as_str()),
                "{file} differs from examples/{name}; delete it there and run `dtkn init`"
            );
        }

        let built = dtkn_in(&project, &["build"]);
        assert!(built.status.success(), "{}", stderr(&built));
    }
}

#[test]
fn init_replaces_no_file_and_points_at_tokens_already_there() {
    let project = dir("init-existing");
    let tokens = r#"{ "space": { "$type": "number", "gap": { "$value": 4 } } }"#;
    fs::write(project.join("tokens.json"), tokens).unwrap();

    let refused = dtkn_in(&project, &["init"]);

    assert_eq!(refused.status.code(), Some(2), "{}", stderr(&refused));

    assert!(
        stderr(&refused).contains(
            "dtkn init never replaces a file; to start from tokens you have, pass --source tokens.json"
        ),
        "{}",
        stderr(&refused)
    );

    assert!(!project.join("dtkn.toml").exists(), "wrote nothing");

    assert_eq!(
        fs::read_to_string(project.join("tokens.json")).unwrap(),
        tokens
    );

    let written = dtkn_in(
        &project,
        &["init", "--source", "tokens.json", "-f", "css,json"],
    );

    assert!(written.status.success(), "{}", stderr(&written));

    assert_eq!(
        fs::read_to_string(project.join("tokens.json")).unwrap(),
        tokens
    );

    let again = dtkn_in(&project, &["init", "--source", "tokens.json"]);
    assert_eq!(again.status.code(), Some(2), "{}", stderr(&again));

    assert!(
        stderr(&again).contains("dtkn.toml already exists"),
        "{}",
        stderr(&again)
    );

    // There is a dtkn.toml now, so passing a source would not help.
    let twice = dtkn_in(&project, &["init"]);
    assert!(!stderr(&twice).contains("--source"), "{}", stderr(&twice));

    let built = dtkn_in(&project, &["build"]);
    assert!(built.status.success(), "{}", stderr(&built));
    assert!(project.join("build/tokens.json").exists());
}

#[test]
fn init_says_why_it_cannot_read_a_source() {
    let project = dir("init-unreadable");
    fs::write(project.join("tokens.json"), b"\xff\xfe").unwrap();

    let refused = dtkn_in(&project, &["init", "--source", "tokens.json"]);

    assert_eq!(refused.status.code(), Some(1));
    assert!(stderr(&refused).contains("UTF-8"), "{}", stderr(&refused));
    assert!(!project.join("dtkn.toml").exists(), "wrote nothing");
}

#[test]
fn init_finds_the_source_from_here_and_names_it_from_the_project() {
    // A monorepo, with tokens in design/ and a configuration in apps/web/.
    let root = dir("init-monorepo");
    fs::create_dir_all(root.join("design")).unwrap();

    fs::copy(
        template("basic/tokens.json"),
        root.join("design/tokens.json"),
    )
    .unwrap();

    let written = dtkn_in(
        &root,
        &[
            "init",
            "apps/web",
            "--source",
            "design/tokens.json",
            "--resolver",
        ],
    );

    assert!(written.status.success(), "{}", stderr(&written));

    let config = fs::read_to_string(root.join("apps/web/dtkn.toml")).unwrap();
    let resolver = fs::read_to_string(root.join("apps/web/tokens.resolver.json")).unwrap();

    assert!(
        config.contains(r#"source = "tokens.resolver.json""#),
        "{config}"
    );

    assert!(
        resolver.contains(r#""$ref": "../../design/tokens.json""#),
        "{resolver}"
    );

    let built = dtkn_in(&root.join("apps/web"), &["build"]);
    assert!(built.status.success(), "{}", stderr(&built));

    let missing = dtkn_in(&root, &["init", "site", "--source", "tokens.json"]);
    assert_eq!(missing.status.code(), Some(2));

    assert!(
        stderr(&missing).contains("tokens.json is not a file"),
        "{}",
        stderr(&missing)
    );

    assert!(!root.join("site").exists(), "wrote nothing");
}

#[test]
fn init_removes_what_it_wrote_when_a_file_cannot_be_written() {
    // A file named `tokens` stops tokens/palette.json from being written. By
    // then, dtkn.toml and tokens.resolver.json exist.
    let project = dir("init-undo");
    fs::write(project.join("tokens"), "mine").unwrap();

    let failed = dtkn_in(&project, &["init", "--themes"]);

    let left: Vec<String> = fs::read_dir(&project)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();

    assert_eq!(failed.status.code(), Some(1), "{}", stderr(&failed));

    assert!(
        stderr(&failed).contains("./tokens: "),
        "{}",
        stderr(&failed)
    );

    assert!(!stdout(&failed).contains("wrote"), "{}", stdout(&failed));
    assert_eq!(left, ["tokens"]);
    assert_eq!(fs::read_to_string(project.join("tokens")).unwrap(), "mine");
}

#[test]
fn init_refuses_themes_with_resolver() {
    let project = dir("init-themes-resolver");

    let refused = dtkn_in(&project, &["init", "--themes", "--resolver"]);

    assert_eq!(refused.status.code(), Some(2), "{}", stderr(&refused));

    assert!(
        stderr(&refused).contains("cannot be used with"),
        "{}",
        stderr(&refused)
    );

    assert_eq!(fs::read_dir(&project).unwrap().count(), 0);
}

#[test]
fn init_puts_a_token_document_in_a_resolver() {
    // With its own template, and with a document that the project already has.
    for source in [None, Some("design.json")] {
        let project = dir(&format!("init-resolver-{}", source.is_some()));
        let mut args = vec!["init", "--resolver", "-f", "css,tailwind"];

        if let Some(source) = source {
            fs::copy(template("basic/tokens.json"), project.join(source)).unwrap();
            args.extend(["--source", source]);
        }

        let written = dtkn_in(&project, &args);
        assert!(written.status.success(), "{}", stderr(&written));

        let config = fs::read_to_string(project.join("dtkn.toml")).unwrap();
        let resolver = fs::read_to_string(project.join("tokens.resolver.json")).unwrap();

        assert!(
            config.contains(r#"source = "tokens.resolver.json""#),
            "{config}"
        );

        assert!(
            resolver.contains(&format!(r#""$ref": "{}""#, source.unwrap_or("tokens.json"))),
            "{resolver}"
        );

        let built = dtkn_in(&project, &["build"]);
        assert!(built.status.success(), "{}", stderr(&built));
    }

    let project = dir("init-resolver-twice");

    fs::write(
        project.join("r.json"),
        r#"{ "version": "2025.10", "resolutionOrder": [] }"#,
    )
    .unwrap();

    let refused = dtkn_in(&project, &["init", "--resolver", "--source", "r.json"]);

    assert!(
        stderr(&refused).contains("is a resolver document already"),
        "{}",
        stderr(&refused)
    );
}

#[test]
fn denies_low_contrast_and_names_the_contexts_it_is_found_in() {
    let project = dir("lint-contrast");

    let color = |hex: &str| {
        let byte = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;

        format!(
            r#"{{ "$type": "color", "$value": {{ "colorSpace": "srgb", "components": [{}, {}, {}] }} }}"#,
            byte(0),
            byte(2),
            byte(4)
        )
    };

    let files = [
        (
            "tokens.json".to_owned(),
            r#"{ "text": { "$value": "{ink}" }, "surface": { "$value": "{paper}" } }"#.to_owned(),
        ),
        (
            "light.json".to_owned(),
            format!(
                r#"{{ "ink": {}, "paper": {} }}"#,
                color("000000"),
                color("ffffff")
            ),
        ),
        (
            "dark.json".to_owned(),
            format!(
                r#"{{ "ink": {}, "paper": {} }}"#,
                color("777777"),
                color("ffffff")
            ),
        ),
        (
            "tokens.resolver.json".to_owned(),
            r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "modifier", "name": "theme", "default": "light",
      "contexts": { "light": [{ "$ref": "light.json" }], "dark": [{ "$ref": "dark.json" }] } },
    { "type": "set", "name": "base", "sources": [{ "$ref": "tokens.json" }] }
  ]
}"#
            .to_owned(),
        ),
        (
            "dtkn.toml".to_owned(),
            "source = \"tokens.resolver.json\"\n\n\
             [[outputs]]\npath = \"out/tokens.css\"\nformat = \"css\"\n\n\
             [lint.rules.low-contrast]\nlevel = \"deny\"\npairs = [\n  \
             { foreground = \"text\", background = \"surface\" },\n]\n"
                .to_owned(),
        ),
    ];

    for (name, contents) in files {
        fs::write(project.join(name), contents).expect("the document can be written");
    }

    let checked = dtkn_in(&project, &["check"]);

    let allowed = dtkn_in(
        &project,
        &["check", "--config", "dtkn.toml", "--allow", "low-contrast"],
    );

    let lines = stderr(&checked);
    assert_eq!(checked.status.code(), Some(1), "{lines}");

    assert!(
        lines.contains(
            "with theme=dark:\ntokens.json:1:13: text: has a contrast ratio of 4.47:1 against \
             surface, less than the 4.5:1 that WCAG 2.2 AA requires [low-contrast]"
        ),
        "{lines}"
    );

    assert!(!lines.contains("theme=light"), "{lines}");
    assert!(allowed.status.success(), "{}", stderr(&allowed));
}

#[test]
fn says_when_a_rule_set_to_run_cannot() {
    let file = dir("lint-unrunnable").join("tokens.json");

    fs::write(&file, r#"{ "n": { "$type": "number", "$value": 1 } }"#)
        .expect("the document can be written");

    let warned = dtkn(&["check", "--warn", "tier-order", text(&file)]);
    let denied = dtkn(&["check", "--deny", "low-contrast", text(&file)]);
    let allowed = dtkn(&["check", "--allow", "tier-order", text(&file)]);

    assert!(warned.status.success(), "{}", stderr(&warned));

    assert!(
        stderr(&warned).contains(
            "warning: tier-order is set to warn but needs tiers in [lint], so it checks nothing \
             [tier-order]"
        ),
        "{}",
        stderr(&warned)
    );

    assert_eq!(denied.status.code(), Some(1), "{}", stderr(&denied));

    assert!(
        stderr(&denied).contains(
            "low-contrast is set to deny but needs pairs in its table in [lint.rules], so it \
             checks nothing [low-contrast]"
        ),
        "{}",
        stderr(&denied)
    );

    assert_eq!(stderr(&allowed), "");
}

#[test]
fn reports_patterns_that_match_nothing_in_any_context_once() {
    let project = dir("lint-patterns");
    let number = r#"{ "$type": "number", "$value": 1 }"#;

    let files = [
        ("light.json".to_owned(), format!(r#"{{ "sys": {{ "a": {number} }} }}"#)),
        (
            "dark.json".to_owned(),
            format!(r#"{{ "sys": {{ "a": {number}, "glow": {number} }} }}"#),
        ),
        (
            "tokens.resolver.json".to_owned(),
            r#"{
  "version": "2025.10",
  "resolutionOrder": [
    { "type": "modifier", "name": "theme", "default": "light",
      "contexts": { "light": [{ "$ref": "light.json" }], "dark": [{ "$ref": "dark.json" }] } }
  ]
}"#
            .to_owned(),
        ),
        (
            "dtkn.toml".to_owned(),
            "source = \"tokens.resolver.json\"\n\n\
             [[outputs]]\npath = \"out/tokens.css\"\nformat = \"css\"\n\n\
             [lint]\ntiers = [\"sys\"]\n\n\
             [lint.rules]\nraw-value = { level = \"warn\", exclude = [\"sys.glow\", \"sys.glwo\"] }\n"
                .to_owned(),
        ),
    ];

    for (name, contents) in files {
        fs::write(project.join(name), contents).expect("the document can be written");
    }

    let checked = dtkn_in(&project, &["check"]);

    let lines = stderr(&checked);
    assert!(checked.status.success(), "{lines}");
    assert_eq!(lines.matches("matches no token").count(), 1, "{lines}");

    assert!(
        lines.contains(
            "warning: tokens.resolver.json: the exclude pattern sys.glwo of raw-value matches \
             no token or group [raw-value]"
        ),
        "{lines}"
    );
}

#[test]
fn prints_completions_for_each_shell() {
    for shell in ["bash", "zsh", "fish", "elvish", "powershell"] {
        let completed = dtkn(&["completions", shell]);
        let script = stdout(&completed);

        assert!(
            completed.status.success(),
            "{shell}: {}",
            stderr(&completed)
        );

        assert!(
            ["build", "check", "export", "deny-warnings"]
                .iter()
                .all(|word| script.contains(word)),
            "{shell}: {script}"
        );
    }

    assert!(!dtkn(&["completions", "tcsh"]).status.success());
}
