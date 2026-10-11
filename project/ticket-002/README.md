# Ticket 002: add root license file

- **ID**: ticket-002
- **Owner**: agent:antigravity
- **Status**: IN_PROGRESS
- **Workflow state**: EDIT
- **Created**: 2026-10-11

## Goal and scope

Add standard Apache-2.0 root `LICENSE` file as declared in `Cargo.toml`.

## Acceptance criteria

- [x] AC-01: Root `LICENSE` exists with standard Apache 2.0 terms.
- [x] AC-02: `./project/governance-check.sh` passes with 0 errors and 0 warnings.
- [x] AC-03: `cargo test` passes cleanly.

## Tracking boundary

This directory contains the minimal reviewed intent. Optional participant prose
and raw command logs are not required delivery output.
