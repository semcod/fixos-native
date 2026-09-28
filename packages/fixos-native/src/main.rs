use fixos_fs::{discover, json_string, measure, PROTOCOL};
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
fn run() -> Result<(), String> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.len() < 2 {
        return Err("usage: fixos-native measure PATH [EXCLUDE...] | discover PATH DEPTH MARKERS_CSV PRUNE_CSV".into());
    }
    let path = Path::new(&args[1]);
    if !path.is_absolute() {
        return Err("PATH must be absolute".into());
    }
    match args[0].to_str() {
        Some("measure") => {
            let m = measure(path, &args[2..]);
            println!("{{\"protocol\":{},\"path\":{},\"bytes\":{},\"entries\":{},\"mtime_ns\":{},\"atime_ns\":{},\"errors\":{}}}",json_string(PROTOCOL),json_string(&path.to_string_lossy()),m.bytes,m.entries,m.mtime_ns,m.atime_ns,strings(&m.errors));
        }
        Some("discover") if args.len() == 5 => {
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
        }
        _ => return Err("unknown command or invalid arguments".into()),
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}
