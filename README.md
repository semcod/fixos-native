# fixos-native

Two dependency-free Rust packages extracted from FixOS filesystem scanning:

- `fixos-fs`: tree measurement and bounded project discovery.
- `fixos-native`: a read-only CLI using the `fixos-scan/v1` JSON protocol.

FixOS retains selection, confirmation and deletion authority. The Rust CLI
never deletes files or executes shell commands.

[Build, installation, protocol and benchmark instructions](docs/information/native-scanner-usage.md).
[Documentation index](docs/README.md).
