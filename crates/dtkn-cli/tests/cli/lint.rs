//! Lint rules, and the levels that flags and `dtkn.toml` give them.

use std::fs;
use std::path::Path;

use crate::support::{dir, dtkn, dtkn_in, fixture, stderr, stdout, text};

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
