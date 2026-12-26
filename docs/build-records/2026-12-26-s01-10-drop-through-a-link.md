# Build Record — S01.10: dropping a gone folder by a path with a link in it

- **Date:** 2026-12-26
- **Item:** Stage Plan S01.10, a defect found by the macOS job on `main`
- **Risk tier:** high-risk (recovery)

## 1. Plan — Task Contract

1. **Outcome:** `rikurid backup --drop FOLDER` recognises a folder that is gone by the path it was used with, and the macOS job on `main` is green again.
2. **Scope:** `drop_folder` in `apps/rikurid/src/backups.rs`. Not included: anything else about backups; the CI setup.
3. **Done when:** a test on Linux fails before the fix and passes after it; the full gate passes; the macOS job passes on this branch; one independent check has no Important finding.
4. **Authority:** a red macOS run on `main` stops the line (`ci.yml`).
5. **Limits:** one task; two repair cycles; two review rounds.

## 2. Defect

The home stores a folder's path without links. A folder that is gone cannot be resolved, so `--drop` compared the path as it was typed. If a part of that path is a link, nothing matched, and `--drop` said that the home has no backups there. On macOS `/tmp` is a link, so two tests of `backup_service` failed there. A relative path failed for the same reason, on every system.

It failed on the safe side: no folder was dropped, and the ID or the path that the health report names did work.

**Why it stayed unseen:** the macOS job runs on `main` only, after a merge. It has failed since pull request 128 (`a67e59e`), and the agent that built 128 to 131 looked only at the pull requests' own checks. The records of these changes do not mention it. Because `cargo test` stops at the first test program that fails, the later test programs of `rikurid` and the crash matrix did not run on macOS in that time.

## 3. Implement

- `real_path` resolves the longest part of the path that is there, and adds the rest.
- No existing test was changed.

## 4. Verify

- **Red first:** `a_folder_that_is_gone_is_dropped_by_any_path_to_it` (a link, and a relative path) fails without the fix.
- **As on macOS:** on Linux, with `TMPDIR` behind a link, the two tests that fail on macOS failed before the fix and pass after it.
  Two others fail in that setup before and after: they compare the printed path with the one they used, and they pass on macOS because `/private/tmp/…` contains `/tmp/…`.
