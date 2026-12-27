//! Write files and standard output.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use crate::failure::Failure;
use crate::paths::Target;

/// Write a file, creating its directory if needed.
pub fn write(path: &Path, text: &str) -> Result<(), Failure> {
    let failed = |error| Failure::File { path: path.to_owned(), error };

    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(failed)?;
    }

    fs::write(path, text).map_err(failed)
}

/// Fail if writing `output` would replace one of the files in `read`, even
/// through a link.
pub fn refuse_to_replace(output: &Path, read: &[PathBuf]) -> Result<(), Failure> {
    let failed = |error| Failure::File { path: output.to_owned(), error };
    let replaced = Target::of(output).map_err(failed)?;

    if read
        .iter()
        .any(|path| Target::of(path).is_ok_and(|read| read.is(&replaced)))
    {
        return Err(Failure::Usage(format!(
            "{}: this output would replace a file that dtkn reads",
            output.display()
        )));
    }

    Ok(())
}

/// Print text to standard output. It is not an error if the output is closed
/// early, such as by `head`. `println!` would panic.
pub fn print(text: &str) -> Result<(), Failure> {
    match std::io::stdout().write_all(text.as_bytes()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            Err(Failure::File { path: PathBuf::from("standard output"), error })
        }
        _ => Ok(()),
    }
}

/// Print text to standard error. If that fails, there is nowhere left to say
/// so.
pub fn print_error(text: &str) {
    let _ = std::io::stderr().write_all(text.as_bytes());
}
