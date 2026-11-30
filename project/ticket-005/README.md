# Ticket 005: Add bounded large-file scanner, batch-measure, scan-dir, and capabilities CLI

- **ID**: ticket-005
- **Owner**: agent:antigravity
- **Status**: IN_PROGRESS
- **Workflow state**: EDIT
- **Created**: 2026-11-29

## Goal and scope

SESSION_EXECUTION_AUTHORIZATION: user request 2026-11-29 ("zrob bump oldo dnowej wersji i wykonaj szwysztkei zadania zalegle projektu oraz PR za pomocą heyasa" / "kontynuuj"); protected publication only. Resolves `PLF-001`..`PLF-004` while preserving retained `stash@{0}` untouched.

Bump `fixos-native` and `fixos-fs` to `0.2.0` (`VERSION`, `Cargo.toml`, `packages/fixos-native/Cargo.toml`, `Cargo.lock`) and implement `capabilities`, `batch-measure`, `scan-dir`, and bounded read-only `large-files` (`fixos-scan/v1`) with hardlink deduplication, sparse `allocated_bytes` vs `logical_bytes`, symlink/pseudo-fs/mount-boundary safety, non-UTF8 path signaling, and truthful `partial`/`complete` error & budget reporting. No deletion capability exists in Rust.

## Acceptance criteria

- [x] AC-01: `fixos-fs` and `fixos-native` expose `capabilities`, `batch-measure`, `scan-dir`, and `large-files` under `fixos-scan/v1` with `0.2.0` version parity and zero external crate dependencies.
- [x] AC-02: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `./project/governance-check.sh --base origin/main` pass cleanly.
