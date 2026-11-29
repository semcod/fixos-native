use fixos_fs::{
    discover, json_string, large_files, measure, measure_batch, scan_dir, Measurement, PROTOCOL,
    VERSION,
};
use std::ffi::OsString;
use std::path::Path;

fn strings(values: &[String]) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(|s| json_string(s))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn measurement_fields(m: &Measurement) -> String {
    format!(
        "\"bytes\":{},\"entries\":{},\"mtime_ns\":{},\"atime_ns\":{},\"errors\":{}",
        m.bytes,
        m.entries,
        m.mtime_ns,
        m.atime_ns,
        strings(&m.errors)
    )
}

fn require_absolute(arg: &OsString) -> Result<&Path, String> {
    let path = Path::new(arg);
    if !path.is_absolute() {
        return Err("PATH must be absolute".into());
    }
    Ok(path)
}

fn run() -> Result<(), String> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.is_empty() {
        return Err(
            "usage: fixos-native capabilities | measure PATH [EXCLUDE...] | batch-measure PATHS... | scan-dir PATH [MIN_BYTES] [EXCLUDE_CSV] | discover PATH DEPTH MARKERS_CSV PRUNE_CSV | large-files MIN_BYTES LIMIT MAX_ENTRIES TIMEOUT_MS ROOTS..."
                .into(),
        );
    }
    match args[0].to_str() {
        Some("capabilities") if args.len() == 1 => {
            println!(
                "{{\"protocol\":{},\"version\":{},\"commands\":[\"measure\",\"batch-measure\",\"scan-dir\",\"discover\",\"large-files\"]}}",
                json_string(PROTOCOL),
                json_string(VERSION)
            );
            return Ok(());
        }
        Some("measure") if args.len() >= 2 => {
            let path = require_absolute(&args[1])?;
            let m = measure(path, &args[2..]);
            println!(
                "{{\"protocol\":{},\"path\":{},{}}}",
                json_string(PROTOCOL),
                json_string(&path.to_string_lossy()),
                measurement_fields(&m)
            );
            return Ok(());
        }
        Some("batch-measure") if args.len() >= 2 => {
            let mut paths = Vec::with_capacity(args.len() - 1);
            for raw in &args[1..] {
                paths.push(require_absolute(raw)?);
            }
            let measured = measure_batch(&paths, &[]);
            let entries: Vec<String> = measured
                .iter()
                .map(|(p, m)| {
                    format!(
                        "{}:{{{}}}",
                        json_string(&p.to_string_lossy()),
                        measurement_fields(m)
                    )
                })
                .collect();
            println!(
                "{{\"protocol\":{},\"measurements\":{{{}}}}}",
                json_string(PROTOCOL),
                entries.join(",")
            );
            return Ok(());
        }
        Some("scan-dir") if (2..=4).contains(&args.len()) => {
            let path = require_absolute(&args[1])?;
            let min_bytes = if args.len() >= 3 {
                args[2]
                    .to_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or("MIN_BYTES must be an unsigned integer")?
            } else {
                0
            };
            let exclude: Vec<OsString> = if args.len() == 4 {
                args[3]
                    .to_string_lossy()
                    .split(',')
                    .filter(|v| !v.is_empty())
                    .map(OsString::from)
                    .collect()
            } else {
                Vec::new()
            };
            let scan = scan_dir(path, min_bytes, &exclude);
            let entries: Vec<String> = scan
                .entries
                .iter()
                .map(|item| {
                    format!(
                        "{{\"name\":{},\"path\":{},{}}}",
                        json_string(&item.name),
                        json_string(&item.path.to_string_lossy()),
                        measurement_fields(&item.measurement)
                    )
                })
                .collect();
            println!(
                "{{\"protocol\":{},\"path\":{},\"entries\":[{}],\"errors\":{}}}",
                json_string(PROTOCOL),
                json_string(&path.to_string_lossy()),
                entries.join(","),
                strings(&scan.errors)
            );
            return Ok(());
        }
        Some("discover") if args.len() == 5 => {
            let path = require_absolute(&args[1])?;
            let depth = args[2]
                .to_str()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|d| *d <= 64)
                .ok_or("DEPTH must be in 0..64")?;
            let split = |s: &OsString| -> Vec<OsString> {
                s.to_string_lossy()
                    .split(',')
                    .filter(|v| !v.is_empty())
                    .map(OsString::from)
                    .collect()
            };
            let d = discover(path, depth, &split(&args[3]), &split(&args[4]));
            let roots: Vec<String> = d
                .roots
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            println!(
                "{{\"protocol\":{},\"path\":{},\"roots\":{},\"errors\":{}}}",
                json_string(PROTOCOL),
                json_string(&path.to_string_lossy()),
                strings(&roots),
                strings(&d.errors)
            );
            return Ok(());
        }
        Some("large-files") if args.len() >= 6 => {
            let min_bytes = args[1]
                .to_str()
                .and_then(|s| s.parse::<u64>().ok())
                .ok_or("MIN_BYTES must be an unsigned integer")?;
            let limit = args[2]
                .to_str()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&v| v >= 1)
                .ok_or("LIMIT must be >= 1")?;
            let max_entries = args[3]
                .to_str()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|&v| v >= 1)
                .ok_or("MAX_ENTRIES must be >= 1")?;
            let timeout_ms = args[4]
                .to_str()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|&v| v >= 1)
                .ok_or("TIMEOUT_MS must be >= 1")?;
            let mut roots = Vec::with_capacity(args.len() - 5);
            for raw in &args[5..] {
                roots.push(require_absolute(raw)?);
            }
            let scan = large_files(&roots, min_bytes, limit, max_entries, timeout_ms);
            let error_samples: Vec<String> = scan
                .error_samples
                .iter()
                .map(|(p, err)| format!("{{\"path\":{},\"errno\":{}}}", json_string(p), err))
                .collect();
            let files: Vec<String> = scan
                .files
                .iter()
                .map(|f| {
                    format!(
                        "{{\"path\":{},\"non_utf8\":{},\"logical_bytes\":{},\"allocated_bytes\":{},\"device\":{},\"inode\":{},\"nlink\":{},\"uid\":{},\"mtime_ns\":{},\"observed_paths\":{}}}",
                        json_string(&f.path),
                        f.non_utf8,
                        f.logical_bytes,
                        f.allocated_bytes,
                        f.dev,
                        f.ino,
                        f.nlink,
                        f.uid,
                        f.mtime_ns,
                        strings(&f.observed_paths)
                    )
                })
                .collect();
            println!(
                "{{\"protocol\":{},\"version\":{},\"status\":{},\"complete\":{},\"budget_exhausted\":{},\"entries_scanned\":{},\"large_paths\":{},\"unique_large_files\":{},\"hardlink_paths_deduplicated\":{},\"symlinks_skipped\":{},\"mounts_skipped\":{},\"pseudo_filesystems_skipped\":{},\"errors\":{},\"error_samples\":[{}],\"files\":[{}]}}",
                json_string(PROTOCOL),
                json_string(VERSION),
                json_string(&scan.status),
                scan.complete,
                scan.budget_exhausted,
                scan.entries_scanned,
                scan.large_paths,
                scan.unique_large_files,
                scan.hardlink_paths_deduplicated,
                scan.symlinks_skipped,
                scan.mounts_skipped,
                scan.pseudo_filesystems_skipped,
                scan.errors,
                error_samples.join(","),
                files.join(",")
            );
            return Ok(());
        }
        _ => {}
    }
    Err("unknown command or invalid arguments".into())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}
