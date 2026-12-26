//! `dtkn migrate`: convert a document from a draft before 2025.10.

use std::path::Path;

use crate::failure::Failure;
use crate::source;
use crate::write::{print, print_error, write};

/// Convert a document from an earlier draft. Reports each change, and then any
/// problems left in the new document.
pub fn migrate(file: &Path, output: Option<&Path>, in_place: bool) -> Result<(), Failure> {
    let name = file.display().to_string();
    let text = source::read(file)?;

    if source::is_resolver(&text) {
        return Err(Failure::Usage(format!(
            "{name} is a resolver document; migrate each token file it uses instead"
        )));
    }

    let upgrade = dtkn::upgrade(&text).map_err(|error| Failure::Invalid(error.in_file(&name)))?;

    for repeated in &upgrade.repeated {
        print_error(&format!("warning: {}\n", repeated.clone().in_file(&name)));
    }

    for change in &upgrade.changes {
        print_error(&format!("{}\n", change.clone().in_file(&name)));
    }

    let target = output.or_else(|| in_place.then_some(file));

    let written = match target {
        Some(target) if upgrade.changes.is_empty() && target == file => {
            print_error(&format!("{name} needs no change\n"));

            None
        }
        Some(target) => {
            write(target, &upgrade.text)?;
            let count = upgrade.changes.len();
            let changes = if count == 1 { "change" } else { "changes" };

            print_error(&format!(
                "wrote {} with {count} {changes}\n",
                target.display()
            ));

            Some(target)
        }
        None => {
            print(&upgrade.text)?;

            None
        }
    };

    // Report the remaining problems where they can be fixed. If a file was
    // written, that is the new file. Otherwise, it is the original.
    let (text, name) = match written {
        Some(target) => (upgrade.text, target.display().to_string()),
        None => (text, name),
    };

    let options = dtkn::Options::default().upgrade(true);

    dtkn::parse_with(&text, &options)
        .map(drop)
        .map_err(|error| Failure::Invalid(error.in_file(&name)))
}
