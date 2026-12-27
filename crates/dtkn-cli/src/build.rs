//! `dtkn build`: write every output in `dtkn.toml`, or check that each is up to
//! date.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use dtkn::Group;

use crate::config::Config;
use crate::failure::Failure;
use crate::lint::Levels;
use crate::report::{self, Severity};
use crate::source::{Input, Source, describe};
use crate::write::{print, print_error, refuse_to_replace, write};
use crate::{check, output};

/// Write every output in a configuration. With `check`, compare each with its
/// file instead. If there is a `[lint]` table, the lint rules run first.
///
/// Nothing is written if a denied rule finds something, or if any output has a
/// problem. If a file can't be written, those before it already are.
pub fn build(path: &Path, check: bool) -> Result<(), Failure> {
    let config = Config::read(path)?;

    if let Some(lint) = &config.lint {
        let levels = Levels::of(lint);
        let lints = levels.lints(Some(lint));
        let mut found = levels.unrunnable(&lints);

        let options = dtkn::Options::default()
            .upgrade(config.upgrade)
            .lints(lints);

        found.extend(check::diagnostics_of(&config.source, &options));

        levels.apply(&mut found);
        print_error(&report::text(&found));

        if found
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
        {
            return Err(Failure::Checked { failed: 1, of: 1 });
        }
    }

    let options = dtkn::Options::default().upgrade(config.upgrade);
    let source = Source::read(&config.source, &options)?;
    let mut read = source.files();
    read.extend([path.to_owned(), config.source.clone()]);

    for output in &config.outputs {
        refuse_to_replace(&output.path, &read)?;
    }

    let mut written = Vec::new();
    // Several outputs often choose the same contexts, so keep their tokens.
    let mut chosen: HashMap<Vec<Input>, Rc<Group>> = HashMap::new();

    for output in &config.outputs {
        let mut tokens = |inputs: Vec<Input>| -> Result<Rc<Group>, Failure> {
            if let Some(tokens) = chosen.get(&inputs) {
                return Ok(Rc::clone(tokens));
            }

            let parsed = source.tokens(&inputs).map_err(|failure| {
                if inputs.is_empty() {
                    return failure;
                }

                // Say which output chose the contexts. The problem may be the
                // choice.
                Failure::Contexts {
                    path: output.path.clone(),
                    inputs: describe(&inputs),
                    failure: Box::new(failure),
                }
            })?;

            let tokens = Rc::new(parsed.tokens);

            chosen.insert(inputs, Rc::clone(&tokens));

            Ok(tokens)
        };

        let light = tokens(output.inputs())?;
        let dark = output.dark_inputs().map(tokens).transpose()?;

        let text = output::render(&light, dark.as_deref(), output.format, &output.options())
            .map_err(|failure| Failure::Output {
                path: output.path.clone(),
                failure: Box::new(failure),
            })?;

        written.push((output.path.as_path(), text));
    }

    if check {
        return compare(&written);
    }

    for (path, text) in written {
        write(path, &text)?;
        print(&format!("wrote {}\n", path.display()))?;
    }

    Ok(())
}

/// Compare each output with its file. Fails if any are missing or out of date.
fn compare(outputs: &[(&Path, String)]) -> Result<(), Failure> {
    let stale: Vec<PathBuf> = outputs
        .iter()
        .filter(|(path, text)| fs::read_to_string(path).ok().as_ref() != Some(text))
        .map(|(path, _)| path.to_path_buf())
        .collect();

    if stale.is_empty() {
        Ok(())
    } else {
        Err(Failure::Stale(stale))
    }
}
