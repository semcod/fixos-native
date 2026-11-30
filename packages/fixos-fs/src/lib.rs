//! Read-only filesystem primitives extracted from FixOS project scanning.
//! No file content reads, symlink following, deletion, or shell execution.

#[cfg(not(unix))]
use std::collections::HashMap;
#[cfg(unix)]
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const PROTOCOL: &str = "fixos-scan/v1";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const PSEUDO_ROOTS: &[&str] = &["/proc", "/sys", "/dev", "/run"];
const MAX_ERROR_SAMPLES: usize = 20;
const MAX_HARDLINK_ALIASES: usize = 20;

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

/// Measure multiple paths sequentially and return `(path, measurement)` pairs.
pub fn measure_batch(paths: &[&Path], exclude: &[OsString]) -> Vec<(PathBuf, Measurement)> {
    paths
        .iter()
        .map(|&p| (p.to_path_buf(), measure(p, exclude)))
        .collect()
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DirEntryMeasurement {
    pub name: String,
    pub path: PathBuf,
    pub measurement: Measurement,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ScanDir {
    pub entries: Vec<DirEntryMeasurement>,
    pub errors: Vec<String>,
}

/// Scan immediate subdirectories of `dir`, surfacing root/entry errors and
/// retaining entries meeting `min_bytes` or carrying measurement errors.
pub fn scan_dir(dir: &Path, min_bytes: u64, exclude: &[OsString]) -> ScanDir {
    let mut scan = ScanDir::default();
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            scan.errors.push(format!("{}: {e}", dir.display()));
            return scan;
        }
    };
    for entry_res in entries {
        let entry = match entry_res {
            Ok(e) => e,
            Err(e) => {
                scan.errors.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        let name = entry.file_name();
        if exclude.contains(&name) {
            continue;
        }
        let child_path = entry.path();
        match fs::symlink_metadata(&child_path) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => continue,
            Err(e) => {
                scan.errors.push(format!("{}: {e}", child_path.display()));
                continue;
            }
        }
        let m = measure(&child_path, exclude);
        if m.bytes >= min_bytes || !m.errors.is_empty() {
            scan.entries.push(DirEntryMeasurement {
                name: name.to_string_lossy().into_owned(),
                path: child_path,
                measurement: m,
            });
        }
    }
    scan.entries.sort_by(|a, b| {
        b.measurement
            .bytes
            .cmp(&a.measurement.bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
    scan
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LargeFileEntry {
    pub path: String,
    pub non_utf8: bool,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub dev: u64,
    pub ino: u64,
    pub nlink: u64,
    pub uid: u32,
    pub mtime_ns: u128,
    pub observed_paths: Vec<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LargeFileScan {
    pub status: String,
    pub complete: bool,
    pub budget_exhausted: bool,
    pub entries_scanned: u64,
    pub large_paths: u64,
    pub unique_large_files: u64,
    pub hardlink_paths_deduplicated: u64,
    pub symlinks_skipped: u64,
    pub mounts_skipped: u64,
    pub pseudo_filesystems_skipped: u64,
    pub errors: u64,
    pub error_samples: Vec<(String, i32)>,
    pub files: Vec<LargeFileEntry>,
}

fn is_pseudo_root(path: &Path) -> bool {
    let lossy = path.to_string_lossy();
    PSEUDO_ROOTS.iter().any(|&p| lossy == p)
}

fn record_large_error(scan: &mut LargeFileScan, path: &Path, err: &std::io::Error) {
    scan.errors += 1;
    if scan.error_samples.len() < MAX_ERROR_SAMPLES {
        scan.error_samples.push((
            path.to_string_lossy().into_owned(),
            err.raw_os_error().unwrap_or(0),
        ));
    }
}

fn entry_meta_fields(info: &fs::Metadata, fallback_id: u64) -> (u64, u64, u64, u64, u32) {
    #[cfg(unix)]
    {
        let _ = fallback_id;
        (
            info.blocks() * 512,
            info.dev(),
            info.ino(),
            info.nlink(),
            info.uid(),
        )
    }
    #[cfg(not(unix))]
    {
        (info.len().div_ceil(512) * 512, 0, fallback_id, 1, 0)
    }
}

/// Bounded read-only inventory of largest regular files (`logical_bytes > min_bytes`).
/// Never follows symlinks, never crosses filesystem boundaries per root, and marks
/// any budget cap or observation error as `status = "partial"`, `complete = false`.
pub fn large_files(
    roots: &[&Path],
    min_bytes: u64,
    limit: usize,
    max_entries: u64,
    timeout_ms: u64,
) -> LargeFileScan {
    let mut scan = LargeFileScan::default();
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
    let mut records: Vec<LargeFileEntry> = Vec::new();
    let mut by_identity: HashMap<(u64, u64), usize> = HashMap::new();
    #[cfg(unix)]
    let mut seen_dirs: HashSet<(u64, u64)> = HashSet::new();
    let mut fallback_counter: u64 = 1;

    for &root in roots {
        if scan.entries_scanned >= max_entries || Instant::now() >= deadline {
            scan.budget_exhausted = true;
            break;
        }
        let root_info = match fs::symlink_metadata(root) {
            Ok(m) => m,
            Err(e) => {
                record_large_error(&mut scan, root, &e);
                continue;
            }
        };
        if !root_info.is_dir() {
            if root_info.file_type().is_symlink() {
                scan.symlinks_skipped += 1;
            }
            continue;
        }
        #[cfg(unix)]
        let root_device = root_info.dev();
        let mut pending = vec![root.to_path_buf()];

        while let Some(dir) = pending.pop() {
            if scan.entries_scanned >= max_entries || Instant::now() >= deadline {
                scan.budget_exhausted = true;
                break;
            }
            if is_pseudo_root(&dir) {
                scan.pseudo_filesystems_skipped += 1;
                continue;
            }
            let dir_info = match fs::symlink_metadata(&dir) {
                Ok(m) => m,
                Err(e) => {
                    record_large_error(&mut scan, &dir, &e);
                    continue;
                }
            };
            if !dir_info.is_dir() {
                if dir_info.file_type().is_symlink() {
                    scan.symlinks_skipped += 1;
                }
                continue;
            }
            #[cfg(unix)]
            {
                if dir_info.dev() != root_device {
                    scan.mounts_skipped += 1;
                    continue;
                }
                if !seen_dirs.insert((dir_info.dev(), dir_info.ino())) {
                    continue;
                }
            }
            let read = match fs::read_dir(&dir) {
                Ok(it) => it,
                Err(e) => {
                    record_large_error(&mut scan, &dir, &e);
                    continue;
                }
            };
            for item in read {
                if scan.entries_scanned >= max_entries || Instant::now() >= deadline {
                    scan.budget_exhausted = true;
                    break;
                }
                scan.entries_scanned += 1;
                let entry = match item {
                    Ok(e) => e,
                    Err(e) => {
                        record_large_error(&mut scan, &dir, &e);
                        continue;
                    }
                };
                let child = entry.path();
                let info = match fs::symlink_metadata(&child) {
                    Ok(m) => m,
                    Err(e) => {
                        record_large_error(&mut scan, &child, &e);
                        continue;
                    }
                };
                if info.file_type().is_symlink() {
                    scan.symlinks_skipped += 1;
                    continue;
                }
                #[cfg(unix)]
                if info.dev() != root_device {
                    scan.mounts_skipped += 1;
                    continue;
                }
                if info.is_dir() {
                    pending.push(child);
                } else if info.file_type().is_file() && info.len() > min_bytes {
                    scan.large_paths += 1;
                    let path_utf8 = child.as_os_str().to_str();
                    let non_utf8 = path_utf8.is_none();
                    let path_str = child.to_string_lossy().into_owned();
                    let (allocated_bytes, dev, ino, nlink, uid) =
                        entry_meta_fields(&info, fallback_counter);
                    fallback_counter += 1;
                    let key = (dev, ino);
                    if let Some(&idx) = by_identity.get(&key) {
                        scan.hardlink_paths_deduplicated += 1;
                        let rec = &mut records[idx];
                        rec.non_utf8 |= non_utf8;
                        if rec.observed_paths.len() < MAX_HARDLINK_ALIASES {
                            rec.observed_paths.push(path_str);
                        }
                        continue;
                    }
                    let idx = records.len();
                    by_identity.insert(key, idx);
                    scan.unique_large_files += 1;
                    records.push(LargeFileEntry {
                        path: path_str.clone(),
                        non_utf8,
                        logical_bytes: info.len(),
                        allocated_bytes,
                        dev,
                        ino,
                        nlink,
                        uid,
                        mtime_ns: nanos(info.modified()),
                        observed_paths: vec![path_str],
                    });
                }
            }
        }
        if scan.budget_exhausted {
            break;
        }
    }

    records.sort_by(|a, b| {
        b.logical_bytes
            .cmp(&a.logical_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });
    records.truncate(limit);
    scan.files = records;
    scan.complete = !scan.budget_exhausted && scan.errors == 0;
    scan.status = if scan.complete {
        "complete".to_owned()
    } else {
        "partial".to_owned()
    };
    scan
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

    #[test]
    fn measures_batch_and_scans_dir_with_error_reporting() {
        let p = fixture();
        let sub1 = p.join("sub1");
        let sub2 = p.join("sub2");
        let missing = p.join("missing");
        fs::create_dir(&sub1).unwrap();
        fs::create_dir(&sub2).unwrap();
        fs::write(sub1.join("file1"), [0; 100]).unwrap();
        fs::write(sub2.join("file2"), [0; 500_000]).unwrap();

        let batch = measure_batch(&[&sub1, &sub2, &missing], &[]);
        assert_eq!(batch.len(), 3);
        assert!(batch[0].1.errors.is_empty());
        assert!(batch[1].1.bytes > batch[0].1.bytes);
        assert!(!batch[2].1.errors.is_empty());

        let scanned = scan_dir(&p, 0, &[]);
        assert!(scanned.errors.is_empty());
        assert_eq!(scanned.entries.len(), 2);
        assert_eq!(scanned.entries[0].name, "sub2");
        assert_eq!(scanned.entries[1].name, "sub1");

        let filtered = scan_dir(&p, 100_000, &[]);
        assert_eq!(filtered.entries.len(), 1);
        assert_eq!(filtered.entries[0].name, "sub2");

        let missing_dir = scan_dir(&missing, 0, &[]);
        assert!(!missing_dir.errors.is_empty());

        fs::remove_dir_all(p).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn large_files_handles_threshold_hardlinks_sparse_symlinks_budget_and_non_utf8() {
        use std::os::unix::ffi::OsStringExt;
        use std::os::unix::fs::{symlink, PermissionsExt};

        let p = fixture();
        let exact = p.join("exact.bin");
        fs::write(&exact, [1; 100]).unwrap();
        let big = fs::File::create(p.join("big.bin")).unwrap();
        big.set_len(2_000_000).unwrap();
        fs::hard_link(p.join("big.bin"), p.join("big_alias.bin")).unwrap();
        fs::create_dir(p.join("nested")).unwrap();
        let medium = p.join("nested/medium.bin");
        fs::write(&medium, [2; 4096]).unwrap();
        symlink(p.join("big.bin"), p.join("link_to_big")).unwrap();

        let non_utf8_name =
            OsString::from_vec(vec![b'b', b'a', b'd', 0xff, b'.', b'b', b'i', b'n']);
        fs::write(p.join(&non_utf8_name), [3; 256]).unwrap();

        let scan = large_files(&[&p], 100, 10, 10_000, 10_000);
        assert!(scan.complete);
        assert_eq!(scan.status, "complete");
        assert_eq!(scan.unique_large_files, 3);
        assert_eq!(scan.hardlink_paths_deduplicated, 1);
        assert_eq!(scan.symlinks_skipped, 1);
        assert_eq!(scan.files.len(), 3);
        assert_eq!(scan.files[0].logical_bytes, 2_000_000);
        assert!(scan.files[0].allocated_bytes < scan.files[0].logical_bytes);
        assert_eq!(scan.files[0].observed_paths.len(), 2);
        assert_eq!(scan.files[1].logical_bytes, 4096);
        assert_eq!(scan.files[2].logical_bytes, 256);
        assert!(scan.files[2].non_utf8);

        // Respect limit
        let limited = large_files(&[&p], 100, 1, 10_000, 10_000);
        assert_eq!(limited.files.len(), 1);
        assert_eq!(limited.unique_large_files, 3);

        // Respect max_entries interruption truthfully
        let capped = large_files(&[&p], 100, 10, 2, 10_000);
        assert!(capped.budget_exhausted);
        assert!(!capped.complete);
        assert_eq!(capped.status, "partial");

        // Missing root produces partial status with non-zero error
        let missing_scan = large_files(&[&p.join("missing")], 0, 10, 100, 5_000);
        assert!(!missing_scan.complete);
        assert_eq!(missing_scan.status, "partial");
        assert_eq!(missing_scan.errors, 1);

        // Unreadable subdirectory triggers partial status when running as non-root
        let locked = p.join("locked");
        fs::create_dir(&locked).unwrap();
        let mut perms = fs::metadata(&locked).unwrap().permissions();
        perms.set_mode(0o000);
        fs::set_permissions(&locked, perms).unwrap();
        let perm_scan = large_files(&[&p], 100, 10, 10_000, 10_000);
        let mut restore = fs::metadata(&locked).unwrap().permissions();
        restore.set_mode(0o700);
        fs::set_permissions(&locked, restore).unwrap();
        assert!(!perm_scan.complete || libc_euid() == 0);

        fs::remove_dir_all(p).unwrap();
    }

    #[cfg(unix)]
    fn libc_euid() -> u32 {
        if let Ok(status) = fs::read_to_string("/proc/self/status") {
            for line in status.lines() {
                if let Some(rest) = line.strip_prefix("Uid:") {
                    if let Some(euid) = rest.split_whitespace().nth(1) {
                        if let Ok(val) = euid.parse::<u32>() {
                            return val;
                        }
                    }
                }
            }
        }
        1000
    }
}
