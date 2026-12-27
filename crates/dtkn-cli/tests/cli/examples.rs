//! The projects in `examples`.

use crate::support::{dtkn, example, stderr, text};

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
