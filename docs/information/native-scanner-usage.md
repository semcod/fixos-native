---
{
  "schema": "wellmanifest.docs/document/v1",
  "id": "native-scanner-usage",
  "kind": "information",
  "version": 1,
  "title": "Build and use the native filesystem scanner",
  "status": "active",
  "owner": "semcod/fixos-native",
  "scope": "repository",
  "created": "2026-09-28",
  "updated": "2026-09-28",
  "review_after": "2026-12-28",
  "source_revision": "6ef05e5721f7d481a8d45993cfa19dec84cb24dd",
  "affected_repositories": [
    "semcod/fixos-native"
  ],
  "evidence": [
    "packages/fixos-fs/src/lib.rs",
    "packages/fixos-native/src/main.rs",
    "packages/fixos-native/benchmarks/compare.py"
  ]
}
---

# Build and use the native filesystem scanner

<!-- docs:section purpose -->
## Purpose

Read-only Rust primitives accelerate filesystem inventory for FixOS.

<!-- docs:section scope -->
## Scope

The library and CLI packages in this repository; selection and deletion remain owned by FixOS.

<!-- docs:section evidence -->
## Evidence

Metadata binds the seed baseline; ticket-001 adds the implementation described here. Cargo tests cover link handling, sparse files, hardlinks, exclusions and discovery. The benchmark script asserts parity before reporting timings.

<!-- docs:section content -->
## Content

### Build and use

```sh
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo build --release
cargo install --path packages/fixos-native --locked
```

FixOS ticket-052 automatically uses `fixos-native` from `PATH` for tree
measurement. Alternatively set `FIXOS_NATIVE_BIN` to the absolute release
binary path. `FIXOS_NATIVE=off` selects Python; a missing, incompatible or
failed native command also falls back to Python. Python installation needs no
Rust compiler. Native project discovery is opt-in via
`FIXOS_NATIVE_DISCOVERY=1`: its process and validation overhead was slower
than Python on the measured small workspace.

```sh
fixos cleanup --venvs-old --days 30 --dry-run
fixos cleanup --venvs-old --projects-path ~/work --days 60
fixos-native measure /absolute/project/.venv
```

Menu option `[9]` prompts for the inactivity period. The default is 30 days.
Inventory includes counts and measured size before selection and confirmation.
`--list`, `--json` and `--dry-run` never remove data. `--yes` explicitly selects
all eligible environments and skips confirmation; revalidation still applies.
Only direct `venv` and `.venv` children of recognized projects are candidates.
Discovery searches four levels below the selected root, excludes hidden and
artifact trees, and stops at a project root. Use a narrower root for deeper trees.

Modification/access times and visible same-user processes are conservative
activity signals, not a complete usage history. Atime can be disabled/delayed;
activity from other machines or users is not observable. Access errors, active
processes, missing `pyvenv.cfg`, symbolic-link paths and mounted subtrees block
removal. Safe deletion needs fd-based POSIX operations (Python 3.11+, or Linux
`/proc` on Python 3.10); other platforms can inventory only. Measured allocated
bytes are not a guarantee of free-space gain (hardlinks, snapshots, compression).
A concurrent writer can still start after the last observation; stop project
work before confirming cleanup. Failures may leave a partially removed venv,
which can be recreated from project dependency files.

### Protocol and verification

`measure PATH [EXCLUDED_NAME ...]` returns `protocol`, `path`, allocated `bytes`,
`entries`, latest `mtime_ns`, latest non-directory/non-link `atime_ns`, and
`errors`. Links are measured without following targets; Unix inode identities
prevent duplicate hardlink accounting. A filesystem boundary is an error.

`discover PATH DEPTH MARKERS_CSV PRUNE_CSV` returns `protocol`, `path`, `roots`
and `errors`. Depth is 0–64. Invalid invocation exits 2. Filesystem observation
errors are returned in JSON and must exclude destructive follow-up.

`capabilities` prints `protocol`, `version`, and supported `commands`.
`batch-measure PATHS...` measures multiple roots under `measurements`.
`scan-dir PATH [MIN_BYTES] [EXCLUDE_CSV]` scans direct non-symlink child
directories descending by bytes and retains directories carrying errors.
`large-files MIN_BYTES LIMIT MAX_ENTRIES TIMEOUT_MS ROOTS...` performs a bounded
read-only large-file inventory (`logical_bytes > MIN_BYTES`) on the same
filesystem per root without following symlinks, surfacing `budget_exhausted`,
`errors`, `error_samples`, `non_utf8`, hardlink aliases, and `complete`.

Reproduce the benchmark from a FixOS checkout containing ticket-052:

```sh
python packages/fixos-native/benchmarks/compare.py \
  --fixos-root /path/to/fixos-checkout \
  --binary target/release/fixos-native
```



<!-- docs:section limitations -->
## Limitations

The implementation has been validated locally on Linux. No remote repository, crate publication, protected CI deployment or merge has been performed. Cross-platform runtime checks remain unverified.

<!-- docs:section next_actions -->
## Next actions

Build the CLI and place it on PATH, or set FIXOS_NATIVE_BIN in a FixOS session. Use --dry-run before confirming any cleanup.
