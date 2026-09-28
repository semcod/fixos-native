//! Read-only filesystem primitives extracted from FixOS project scanning.
//! No file content reads, symlink following, deletion, or shell execution.
#[cfg(unix)]
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PROTOCOL: &str = "fixos-scan/v1";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Measurement {
    pub bytes: u64,
    pub entries: u64,
    pub mtime_ns: u128,
    pub atime_ns: u128,
    pub errors: Vec<String>,
}

fn nanos(time: std::io::Result<SystemTime>) -> u128 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

/// Count allocated bytes once per inode. Symlinks count only their own storage.
/// Directory access times are excluded because directory enumeration changes them.
pub fn measure(path: &Path, exclude: &[OsString]) -> Measurement {
    let mut result = Measurement::default();
    let mut stack = vec![path.to_owned()];
    #[cfg(unix)]
    let mut seen = HashSet::new();
    #[cfg(unix)]
    let mut device = None;
    while let Some(current) = stack.pop() {
        let info = match fs::symlink_metadata(&current) {
            Ok(m) => m,
            Err(e) => {
                result.errors.push(format!("{}: {e}", current.display()));
                continue;
            }
        };
        #[cfg(unix)]
        {
            let root_device = *device.get_or_insert(info.dev());
            if info.dev() != root_device {
                result
                    .errors
                    .push(format!("{}: filesystem boundary", current.display()));
                continue;
            }
        }
        result.entries += 1;
        result.mtime_ns = result.mtime_ns.max(nanos(info.modified()));
        if !info.is_dir() && !info.file_type().is_symlink() {
            result.atime_ns = result.atime_ns.max(nanos(info.accessed()));
        }
        #[cfg(unix)]
        if seen.insert((info.dev(), info.ino())) {
            result.bytes += info.blocks() * 512;
        }
        #[cfg(not(unix))]
        {
            result.bytes += info.len().div_ceil(512) * 512;
        }
        if info.is_dir() {
            match fs::read_dir(&current) {
                Ok(entries) => {
                    for entry in entries {
                        match entry {
                            Ok(e) if !exclude.contains(&e.file_name()) => stack.push(e.path()),
                            Ok(_) => {}
                            Err(e) => result.errors.push(format!("{}: {e}", current.display())),
                        }
                    }
                }
                Err(e) => result.errors.push(format!("{}: {e}", current.display())),
            }
        }
    }
    result
}

#[derive(Debug, Default)]
pub struct Discovery {
    pub roots: Vec<PathBuf>,
    pub errors: Vec<String>,
}

/// Bounded project discovery; never descend into artifacts, links or nested projects.
pub fn discover(
    base: &Path,
    max_depth: usize,
    markers: &[OsString],
    prune: &[OsString],
) -> Discovery {
    let mut result = Discovery::default();
    let mut stack = vec![(base.to_owned(), 0)];
    while let Some((current, depth)) = stack.pop() {
        let metadata = match fs::symlink_metadata(&current) {
            Ok(m) if m.is_dir() => m,
            Ok(_) => continue,
            Err(e) => {
                result.errors.push(format!("{}: {e}", current.display()));
                continue;
            }
        };
        let _ = metadata;
        match fs::read_dir(&current) {
            Ok(entries) => {
                let mut children = Vec::new();
                let mut found = false;
                for entry in entries {
                    match entry {
                        Ok(e) => {
                            let name = e.file_name();
                            if markers.contains(&name) && e.path().exists() {
                                found = true;
                            }
                            if depth < max_depth
                                && !name.to_string_lossy().starts_with('.')
                                && !prune.contains(&name)
                            {
                                children.push((e.path(), depth + 1));
                            }
                        }
                        Err(e) => result.errors.push(format!("{}: {e}", current.display())),
                    }
                }
                if found {
                    result.roots.push(current);
                } else {
                    stack.extend(children);
                }
            }
            Err(e) => result.errors.push(format!("{}: {e}", current.display())),
        }
    }
    result.roots.sort();
    result
}

/// JSON string encoding without a runtime dependency. Control characters are escaped.
pub fn json_string(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            c if c <= '\u{1f}' => result.push_str(&format!("\\u{:04x}", c as u32)),
            c => result.push(c),
        }
    }
    result.push('"');
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn discovery_does_not_follow_links_or_accept_broken_markers() {
        use std::os::unix::fs::symlink;
        let p = fixture();
        fs::create_dir(p.join("real")).unwrap();
        fs::write(p.join("real/pyproject.toml"), "").unwrap();
        symlink(p.join("real"), p.join("alias")).unwrap();
        fs::create_dir(p.join("broken")).unwrap();
        symlink(p.join("missing"), p.join("broken/pyproject.toml")).unwrap();
        let d = discover(&p, 4, &["pyproject.toml".into()], &[]);
        assert_eq!(d.roots, vec![p.join("real")]);
        assert!(d.errors.is_empty());
        fs::remove_dir_all(p).unwrap();
    }

    fn fixture() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "fixos-fs-{}-{}",
            std::process::id(),
            nanos(Ok(SystemTime::now()))
        ));
        fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn counts_files_exclusions_and_errors() {
        let p = fixture();
        fs::write(p.join("source"), b"hello").unwrap();
        fs::create_dir(p.join("venv")).unwrap();
        fs::write(p.join("venv/large"), [0; 4096]).unwrap();
        let full = measure(&p, &[]);
        let source = measure(&p, &["venv".into()]);
        assert_eq!(full.entries, 4);
        assert_eq!(source.entries, 2);
        assert!(full.bytes > source.bytes);
        assert!(!measure(&p.join("missing"), &[]).errors.is_empty());
        fs::remove_dir_all(p).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn hardlinks_sparse_files_and_symlinks() {
        use std::os::unix::fs::symlink;
        let p = fixture();
        let file = fs::File::create(p.join("sparse")).unwrap();
        file.set_len(1_000_000).unwrap();
        let before = measure(&p, &[]);
        fs::hard_link(p.join("sparse"), p.join("hard")).unwrap();
        assert_eq!(measure(&p, &[]).bytes, before.bytes);
        symlink(&p, p.join("loop")).unwrap();
        let m = measure(&p, &[]);
        assert_eq!(m.entries, 4);
        assert!(m.bytes < 1_000_000);
        assert!(m.errors.is_empty());
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn discovers_projects_without_artifact_descent() {
        let p = fixture();
        fs::create_dir_all(p.join("org/repo/node_modules/dependency")).unwrap();
        fs::write(p.join("org/repo/pyproject.toml"), "").unwrap();
        fs::write(
            p.join("org/repo/node_modules/dependency/pyproject.toml"),
            "",
        )
        .unwrap();
        let markers = vec!["pyproject.toml".into()];
        assert!(discover(&p, 1, &markers, &[]).roots.is_empty());
        assert_eq!(
            discover(&p, 4, &markers, &["node_modules".into()]).roots,
            vec![p.join("org/repo")]
        );
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn quotes_json_controls() {
        assert_eq!(json_string("a\n\"\\\tż"), "\"a\\u000a\\\"\\\\\\u0009ż\"");
    }
}
