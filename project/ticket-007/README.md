# Ticket 007: Align manifest workstream ownership for standard adoption

- **ID**: ticket-007
- **Owner**: unresolved:human
- **Status**: IN_PROGRESS
- **Workflow state**: EDIT
- **Created**: 2026-12-27

## Goal and scope

Align workstream ownership in `.governance/manifest.json` so `semcod/fixos-native` can adopt `wellmanifest/new-project` `0.20.186` (`d27c2562dc9f0d4caa8c0ce77be9db98658e29ac`):
- Move `.gitignore` and `LICENSE*` from `integration.ownedPaths` to `governance.ownedPaths`.
- Remove `.governance/*`, `.subactor/manifest.json`, `AGENTS.md`, `README.md`, and `packages/**` duplicates from `integration.ownedPaths` and `integration.requiredForPaths`.

## Acceptance criteria

- [x] AC-01: `./project/governance-check.sh --actor ci` passes and `create_adoption_lock.py --check --allocation-plan` (from `0.20.186`) succeeds without ownership conflicts.

## Tracking boundary

This directory contains the minimal reviewed intent. Optional participant prose
and raw command logs are not required delivery output.
