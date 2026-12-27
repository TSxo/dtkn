//! `dtkn build`.

use std::fs;

use crate::support::{dir, dtkn, dtkn_in, fixture, paper_and_ink, stderr, stdout, text};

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
        "dtkn.toml: out: two outputs write to this file\n"
    );

    // The same path can be written in several ways.
    let project = dir("same-path-again");
    let full = project.join("out");

    fs::write(project.join("tokens.json"), "{}").expect("the tokens can be written");

    for again in ["./a/../out", text(&full)] {
        let config = format!(
            "source = \"tokens.json\"\n\n[[outputs]]\npath = \"out\"\nformat = \"css\"\n\n\
             [[outputs]]\npath = '{again}'\nformat = \"json\"\n"
        );

        fs::write(project.join("dtkn.toml"), config).expect("the configuration can be written");

        let refused = dtkn_in(&project, &["build"]);

        assert_eq!(refused.status.code(), Some(2));

        assert_eq!(
            stderr(&refused),
            format!("dtkn.toml: {again}: two outputs write to this file\n")
        );
    }
}

/// Writing to one hard link changes the others.
#[cfg(unix)]
#[test]
fn never_builds_over_a_hard_link() {
    let project = paper_and_ink(
        "hard-links",
        "format = \"css\"\n\n[[outputs]]\npath = \"again\"\nformat = \"json\"\n",
    );

    let refused = |link: &str, to: &str, message: &str| {
        let link = project.join(link);

        fs::hard_link(project.join(to), &link).expect("the link can be made");

        let built = dtkn_in(&project, &["build"]);

        assert_eq!(built.status.code(), Some(2));
        assert_eq!(stderr(&built), message);

        fs::remove_file(link).expect("the link can be removed");
    };

    refused(
        "out",
        "ink.json",
        "out: this output would replace a file that dtkn reads\n",
    );

    let built = dtkn_in(&project, &["build"]);
    assert!(built.status.success(), "{}", stderr(&built));

    fs::remove_file(project.join("again")).expect("the output can be removed");

    refused(
        "again",
        "out",
        "dtkn.toml: again: two outputs write to this file\n",
    );
}

#[test]
fn never_builds_over_a_file_it_reads() {
    let dir = dir("over-a-source");
    let tokens = r#"{ "n": { "$type": "number", "$value": 1 } }"#;

    let resolver = r#"{
  "version": "2025.10",
  "modifiers": { "unused": { "contexts": { "a": [], "b": [{ "$ref": "unused.json" }] } } },
  "resolutionOrder": [
    { "type": "set", "name": "base", "sources": [{ "$ref": "base.json" }] },
    { "type": "modifier", "name": "theme", "default": "light",
      "contexts": { "light": [], "dark": [{ "$ref": "dark.json" }] } }
  ]
}"#;

    fs::write(dir.join("base.json"), tokens).expect("the tokens can be written");
    fs::write(dir.join("tokens.resolver.json"), resolver).expect("the resolver can be written");

    fs::write(dir.join("dark.json"), tokens).expect("the tokens can be written");

    fs::write(dir.join("unused.json"), tokens).expect("the tokens can be written");

    for (source, path) in [
        ("base.json", "./base.json"),
        ("base.json", "missing/../base.json"),
        ("base.json", "dtkn.toml"),
        ("tokens.resolver.json", "tokens.resolver.json"),
        ("tokens.resolver.json", "base.json"),
        // The output uses the light theme, so this file is not read.
        ("tokens.resolver.json", "dark.json"),
        // Nothing uses this modifier, but the document names its file.
        ("tokens.resolver.json", "unused.json"),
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
