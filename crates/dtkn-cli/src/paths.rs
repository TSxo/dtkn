//! Compare paths, and write one relative to another.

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

/// The full path that `path` leads to, with links followed. Two ways to write
/// the same path give the same result, even if the file doesn't exist yet.
/// Parts that don't exist are added as they are.
fn canonical(path: &Path) -> io::Result<PathBuf> {
    let mut full = PathBuf::new();

    // A `..` can lead from a missing directory back to one that exists, so look
    // for links after every part.
    for part in std::path::absolute(path)?.components() {
        match part {
            Component::ParentDir => {
                full.pop();
            }
            Component::CurDir => {}
            part => {
                full.push(part);

                if let Ok(real) = fs::canonicalize(&full) {
                    full = real;
                }
            }
        }
    }

    Ok(full)
}

/// Where a path leads, to compare with where others lead.
pub struct Target {
    /// The full path, from [`canonical`].
    path: PathBuf,

    /// The file's number on its device, if it exists. Hard links have the same
    /// one. Rust can't read this on Windows yet, so there it is always `None`.
    file: Option<(u64, u64)>,
}

impl Target {
    /// Find where `path` leads.
    pub fn of(path: &Path) -> io::Result<Self> {
        let path = canonical(path)?;

        #[cfg(unix)]
        let file = {
            use std::os::unix::fs::MetadataExt as _;

            fs::metadata(&path)
                .ok()
                .map(|file| (file.dev(), file.ino()))
        };

        #[cfg(not(unix))]
        let file = None;

        Ok(Self { path, file })
    }

    /// Whether writing to one would replace the other.
    pub fn is(&self, other: &Self) -> bool {
        self.path == other.path || (self.file.is_some() && self.file == other.file)
    }
}

#[cfg(test)]
mod tests {
    use super::{Target, canonical, relative};

    #[cfg(unix)]
    #[test]
    fn tells_hard_links_from_copies() {
        let root = std::env::temp_dir().join(format!("dtkn-hard-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("tokens.json"), "{}").unwrap();
        std::fs::write(root.join("copy.json"), "{}").unwrap();
        std::fs::hard_link(root.join("tokens.json"), root.join("linked.json")).unwrap();

        let target = |name: &str| Target::of(&root.join(name)).unwrap();

        assert!(target("tokens.json").is(&target("linked.json")));
        assert!(!target("tokens.json").is(&target("copy.json")));

        // Neither exists yet.
        assert!(!target("a.css").is(&target("b.css")));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_where_a_path_leads_before_its_directories_exist() {
        let root = std::env::temp_dir().join(format!("dtkn-canonical-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("design")).unwrap();
        std::fs::write(root.join("design/tokens.json"), "{}").unwrap();

        let same = |a: &str, b: &str| {
            let (a, b) = (canonical(&root.join(a)), canonical(&root.join(b)));

            assert_eq!(a.unwrap(), b.unwrap());
        };

        same("design/missing/../tokens.json", "design/tokens.json");
        same("missing/../design/./tokens.json", "design/tokens.json");
        same("build/a/../new.css", "build/new.css");

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("design", root.join("linked")).unwrap();

            same("missing/../linked/tokens.json", "design/tokens.json");
            same("missing/../linked/new.css", "design/new.css");
            same("linked/../design/new.css", "design/new.css");
        }

        let _ = std::fs::remove_dir_all(&root);
    }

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
