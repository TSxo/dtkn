//! `dtkn completions`.

use crate::support::{dtkn, stderr, stdout};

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
