//! Relative paths from one directory to a file.

use std::path::{Component, Path, PathBuf};
use std::{fs, io};

/// The path from the directory `from` to the file `to`, which must exist. Uses
/// `/` on every system. Both paths start from the current directory, and links
/// are followed. If the two have nothing in common, such as on different
/// drives, the result is an absolute path.
pub fn relative(from: &Path, to: &Path) -> io::Result<String> {
    let to = fs::canonicalize(to)?;
    let from = canonical(from)?;

    let common = from
        .components()
        .zip(to.components())
        .take_while(|(a, b)| a == b)
        .count();

    if common == 0 {
        return Ok(to.to_string_lossy().into_owned());
    }

    let up = from.components().count() - common;

    let parts: Vec<String> = std::iter::repeat_n("..".to_owned(), up)
        .chain(
            to.components()
                .skip(common)
                .map(|part| part.as_os_str().to_string_lossy().into_owned()),
        )
        .collect();

    Ok(parts.join("/"))
}

/// The full path of `dir`, with links followed. Parts that don't exist yet
/// are added as they are.
fn canonical(dir: &Path) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(dir)?;

    let existing = absolute
        .ancestors()
        .find(|ancestor| ancestor.exists())
        .unwrap_or(&absolute);

    let mut path = fs::canonicalize(existing)?;

    for part in absolute
        .strip_prefix(existing)
        .unwrap_or_else(|_| Path::new(""))
        .components()
    {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            Component::CurDir => {}
            part => path.push(part),
        }
    }

    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::relative;

    #[test]
    fn writes_the_source_from_the_directory_dtkn_toml_goes_in() {
        let root = std::env::temp_dir().join(format!("dtkn-relative-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("design")).unwrap();
        std::fs::write(root.join("design/tokens.json"), "{}").unwrap();
        let tokens = root.join("design/tokens.json");

        for (dir, written) in [
            (root.clone(), "design/tokens.json"),
            (root.join("design"), "tokens.json"),
            (root.join("apps/web"), "../../design/tokens.json"),
            (root.join("apps/../site"), "../design/tokens.json"),
        ] {
            assert_eq!(relative(&dir, &tokens).unwrap(), written, "{dir:?}");
        }

        let _ = std::fs::remove_dir_all(&root);
    }
}
