//! Write a project's files. If one exists or cannot be written, none are
//! written.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use super::plan::{Plan, Project};
use crate::failure::Failure;
use crate::write::{print, print_error};

/// Write the project's files to `dir`. If any of them exists, nothing is
/// written. If writing one fails, those already written are removed.
pub fn init(dir: &Path, project: &Project) -> Result<(), Failure> {
    let Plan { files, problem } = project.plan(dir)?;

    let existing: Vec<String> = files
        .iter()
        .map(|(path, _)| dir.join(path))
        .filter(|path| path.exists())
        .map(|path| path.display().to_string())
        .collect();

    if !existing.is_empty() {
        let exist = if existing.len() == 1 {
            "exists"
        } else {
            "exist"
        };

        let mut message = format!(
            "{} already {exist}, and dtkn init never replaces a file",
            existing.join(", ")
        );

        // If the project has a token file but no dtkn.toml, the user probably
        // meant to pass it as the source.
        let tokens = files
            .iter()
            .map(|(path, _)| path)
            .find(|path| path.as_os_str() != "dtkn.toml" && dir.join(path).exists());

        if project.source.is_none()
            && !dir.join("dtkn.toml").exists()
            && let Some(tokens) = tokens
        {
            // --source starts from the current directory, not from `dir`.
            let tokens = if dir == Path::new(".") {
                tokens.clone()
            } else {
                dir.join(tokens)
            };

            let _ = write!(
                message,
                "; to start from tokens you have, pass --source {}",
                tokens.display()
            );
        }

        return Err(Failure::Usage(message));
    }

    if let Some(problem) = problem {
        print_error(&format!(
            "note: {problem}\nrun `dtkn check` to see every problem\n"
        ));
    }

    let mut written = Written::default();

    for (path, text) in &files {
        if let Err(failure) = written.create(&dir.join(path), text) {
            written.undo();
            return Err(failure);
        }
    }

    for path in &written.files {
        print(&format!("wrote {}\n", path.display()))?;
    }

    let here = if dir == Path::new(".") {
        String::new()
    } else {
        format!(" in {}", dir.display())
    };

    print(&format!(
        "run `dtkn build`{here} to write the outputs in dtkn.toml\n"
    ))
}

/// The files and directories created so far, to remove if a later file cannot
/// be written.
#[derive(Debug, Default)]
struct Written {
    /// Each file created, in order.
    files: Vec<PathBuf>,

    /// Each directory created.
    dirs: Vec<PathBuf>,
}

impl Written {
    /// Create the file at `path`, and its directory if needed. Fails if the
    /// file exists.
    fn create(&mut self, path: &Path, text: &str) -> Result<(), Failure> {
        let failed = |error| Failure::File { path: path.to_owned(), error };

        if let Some(parent) = path.parent() {
            let missing = parent
                .ancestors()
                .take_while(|dir| !dir.as_os_str().is_empty() && !dir.exists())
                .map(Path::to_owned);

            self.dirs.extend(missing);

            fs::create_dir_all(parent)
                .map_err(|error| Failure::File { path: parent.to_owned(), error })?;
        }

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(failed)?;

        self.files.push(path.to_owned());

        file.write_all(text.as_bytes()).map_err(failed)
    }

    /// Remove every file created. Then remove the directories created, starting
    /// with the innermost, if they are empty.
    fn undo(mut self) {
        for file in self.files.iter().rev() {
            let _ = fs::remove_file(file);
        }

        self.dirs
            .sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));

        for dir in &self.dirs {
            let _ = fs::remove_dir(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Written;

    #[test]
    fn creates_a_file_only_if_none_is_there() {
        let dir = std::env::temp_dir().join(format!("dtkn-init-{}", std::process::id()));
        let path = dir.join("nested/file.txt");
        let _ = std::fs::remove_dir_all(&dir);

        let mut written = Written::default();

        written
            .create(&path, "first")
            .expect("creates the file and its directories");

        assert!(written.create(&path, "second").is_err());

        assert_eq!(
            std::fs::read_to_string(&path).ok().as_deref(),
            Some("first")
        );

        written.undo();

        assert!(
            !dir.exists(),
            "removes the file and the directories it made"
        );
    }
}
