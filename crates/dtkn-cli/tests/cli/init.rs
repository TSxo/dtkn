//! `dtkn init`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::support::{dir, dtkn_in, example, stderr, stdout};

/// A file in `templates`, which `dtkn init` writes.
fn template(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("templates")
        .join(name)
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
