# Ticket 001: Rust filesystem scanner library and CLI

- **ID**: ticket-001
- **Owner**: codex:fixos-native-001-20260928
- **Status**: IN_PROGRESS
- **Workflow state**: VALIDATION
- **Created**: 2026-09-28

## Goal and scope

SESSION_EXECUTION_AUTHORIZATION: user requested extraction of FixOS scanning into new Rust packages and integration for scan speed. HOME semcod; runtime owner semcod; adopt immutable wellmanifest/new-project 0.20.32. A local seed baseline was created before implementation; acceptedBaseSha is the actual seed HEAD. No external Git effect is authorized or performed.

Implement a reusable filesystem library and a CLI protocol. Retain symbolic-link safety, hardlink deduplication, sparse-file accounting, error reporting and measurement parity with Python. Never implement removal in Rust. Canonical user instructions and protocol live in README.md.

## Acceptance criteria

- [x] AC-01: Cargo tests, formatting, clippy and governance pass.
- [x] AC-02: FixOS integration and native/Python parity pass; timings are measured on identical fixtures.

## Validation and delivery

5 Rust tests passed; cargo fmt, cargo clippy and the managed governance gate pass. FixOS ticket-052 ran 619 unit/CLI tests with the release binary, including protocol parity. The reproducible benchmark is packages/fixos-native/benchmarks/compare.py; it checks parity before printing timings. Native discovery remains opt-in because it was slower in the measured fixture.

Canonical instructions: [native scanner usage](../../docs/information/native-scanner-usage.md). No remote repository, crate publication, PR, merge or deployment has been created. Preserve this linked checkout for local use and future authorized publication.
