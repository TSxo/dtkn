//! `dtkn check`, without lint rules.

use std::fs;

use crate::support::{dir, dtkn, dtkn_in, fixture, stderr, stdout, text};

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
