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
- **Full gate** (`7e141a2`): PASS, 15 steps. Only this record changed after that.
- **macOS job** on this branch at `7e141a2` (run 51921832938, started by hand): green, tests and crash matrix. The crash matrix covers what 128 to 131 added.
- **Mutants** on the changed lines: 3, all caught.

### Independent verifier, round 1, at `7e141a2`: PASS, no Important finding

It compared the real program with the one on `main` for some twenty paths. No unknown path dropped a folder, and never more than one was dropped. Nits, all left as they are:

- **A link that now points elsewhere:** `--drop` takes the folder at the place it points to today, as it already did for a folder that is there. The answer names the real path and the ID.
- **An ID** can also be the name of a folder in the current directory. If that one is known and gone, it is dropped. The answer names it.
- **Not every path works:** a link whose own target is gone, or a path through a missing part and back (`nope/../stick`), is still refused. The ID and the real path work.
- The Ubuntu gate on `main` failed once as well, after 128. That was the backup property, with a `--drop` that dropped two folders at once. 129 changed that: it now drops none and lists them.

## 5. Close Out

- **Outcome:** a gone folder is dropped by the path it was used with, also through a link or as a relative path.
- **Evidence:** the red test, the full gate, the macOS job and the independent check, all at `7e141a2`.
- **Safety:** no live node, no new package, table or file format. A dropped folder is not changed.
- **Limits used:** no repair cycle; one review round.
- **Status:** ready. High-risk, so the owner merges it.
- **Next:** the next open item of Stage 01. After each merge, the agent also looks at the macOS job on `main`.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| A link whose own target is gone | Deferred | Refused on the safe side, and the ID works | If seen in use |
