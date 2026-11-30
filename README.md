# fixos-native

Two dependency-free Rust packages (`0.2.0`) extracted from FixOS filesystem scanning:

- `fixos-fs`: tree measurement, batch/directory scanning, bounded project discovery, and bounded large-file inventory.
- `fixos-native`: a read-only CLI using the `fixos-scan/v1` JSON protocol (`capabilities`, `measure`, `batch-measure`, `scan-dir`, `discover`, `large-files`).

FixOS retains selection, confirmation and deletion authority. The Rust CLI
never deletes files or executes shell commands.

[Build, installation, protocol and benchmark instructions](docs/information/native-scanner-usage.md).
[Documentation index](docs/README.md).
