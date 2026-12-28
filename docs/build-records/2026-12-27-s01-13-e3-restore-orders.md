# Build Record — S01.13: E3, no order of events brings something forgotten back

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-27
- **Stage item:** S01.13, experiment E3 of the [Stage Plan](../../doc/Rikuri_Pi_Foundation0_Rebaselined_Stage_Plan_v2.1.md)'s Experiment register
- **Risk tier:** routine as planned: tests and documents only. If the experiment finds a defect in the program, its correction is high-risk and the owner merges.

## 1. Plan — Task Contract

1. **Outcome:** The owner can rely on "forget" for backups too: whatever the order of writing, forgetting, backing up, copying, losing and restoring, Rikuri's own restore does not bring back a forgotten thing without saying so.
2. **Scope:** a property test over random orders through the real `rikurid backup` and `rikurid restore`, and its outcome in the Experiment register; the existing test `no_order_of_events_brings_something_forgotten_back`, which can fail by chance ([found here](2026-12-27-s01-02-ideas.md)). Not included: any new behaviour, the other open items of Stage 01, E7, revoked grants (owed before Stage 6, [record](2026-12-27-s01-15-inert-grants.md)).
3. **Done when:** the E3 method of the register is covered (A, forget, B; wipe; restore each with the record; A without it; random orders); the test notices defects planted in the program; it does not depend on chance in the gate; a long run with random seeds passes; the chance failure is reproduced and corrected; the full gate passes; one independent check has no Important finding.
4. **Authority:** the next open item of the Stage Plan that needs no owner decision. Repository tools, own branch, commits, push, pull request. No new package.
5. **Limits:** one task; two repair cycles; two review rounds. The register gives E3 two weeks.

**Kill criterion, from the register, unchanged:** if the guarantee cannot be proven, F6 stays red and revocation and restore are redesigned; a weaker promise needs the owner.

I will know this works when a defect planted in the restore makes the test fail, and the program as it is does not.

**Documents read first** (owner, 2026-12-26), at `a05d47f`: `AGENTS.md`, `REVIEW.md`, the Stage Plan (Stage 01, Experiment register), the PRD's recovery row, Test Strategy §9 and §9.1, ADR 0014, and the records of S01.10. They agree on E3. Why this item and not another open one: S01.01, S01.12 and S01.14 are not settled by this task and are left as they are; S01.09 needs questions from the owner's real history; E7 (S01.16) needs S01.09 and new packages, which the owner decides.

## 2. Design

A test of random orders existed since S01.10, with one folder, texts and claims. It predicts what each step does, so it can only cover what it can predict. The new one, `apps/rikurid/tests/backup_service/orders.rs`, keeps a **diary** instead: what the owner wrote, and when they forgot it. After each step it reads everything back and compares.

- **What happens at random:** six kinds of things are written (text, chat, idea, artifact, claim, concept with a claim) and forgotten. Two sticks, and up to two copies of them, are connected at two places, swapped, and put away. A stick's list of what was forgotten is lost, or replaced by any older one. The computer is lost at any moment, with no last start to tell the sticks, and restored from any backup on a connected stick. Backups and restores run through the real program.
- **The rules** are at the top of the file. In short: what was never forgotten comes back; what a stick's list names does not; anything else forgotten that is back was announced, by printed times it was forgotten in or, where a list was lost now or before, by a warning without times; a forget names each stick it did not reach; a whole stick is refused only if its list and the backup have another gap (ADR 0014 §2), and then always; and what is gone is gone from every command, search, the pages and every file of the home.
- **A restored home is looked into before it is opened,** and then opened with every stick pulled out. Rikuri forgets again at its first start what a restore missed. That is a second safety net, and it hid the first one's defects from this test.
- **No chance in the gate:** it runs 12 fixed orders. `PROPTEST_CASES=1000` runs as many random ones as wanted.

## 3. Implement

- New: `orders.rs`, as a module of `backup_service.rs`, whose helpers it uses.
- **Changes to existing tests:** the body of `no_order_of_events_brings_something_forgotten_back` moved into the function `follow`, so that fixed steps can use it too. In it, where `--drop FOLDER` finds several folders that were used there, the test now drops each by its ID, as the answer says. The program was right to refuse, and the test did not know that answer. A check of the answer to `--drop FOLDER` was lost in that commit (`f7ac447`) and put back after review.
- No change to the program, no new package.

## 4. Verify

**The chance failure.** `a_restored_home_that_names_two_lost_folders_goes_on` follows the reported steps. Red at `29d916f`: "2 folders were last used there, and none was dropped". Green at `f7ac447`.

**Long run**, random seeds, release build, in a cloud container with made-up data, on the test as corrected after review (`252de46`): 4,000 orders, no failure. Before that correction, 10,000 orders with 33,466 restores had passed too.

| What happened in it | Times |
| --- | --- |
| Restores | 13,281 |
| … that left out something their backup had | 2,080 |
| … refused, because a list was lost, too old or not to be trusted | 2,547 |
| Forgotten things that came back, each announced | 1,231 |
| Places where a forget named a stick it did not reach | 4,809 |
| Copies the owner was asked about | 323 |

**Defects planted in the program,** one at a time in a scratch copy, with the corrected test. "Gate" is the 12 fixed orders; "long" is how many of four random runs of 250 orders failed.

| Planted | Gate | Long |
| --- | --- | --- |
| None | passes | see above |
| The restore does not forget what the list names | noticed | 4 of 4 |
| Concepts and claims are left out of that | noticed | 4 of 4 |
| A list that is older than a backup beside it is trusted | noticed | 4 of 4 |
| A list written by a home with another gap is trusted | not noticed | 4 of 4 |
| Every list with a gap is refused | not noticed | 4 of 4 |
| A copy passes for its original | noticed | 4 of 4 |
| A restored home does not note what it cannot know | noticed | 4 of 4 |
| The restore does not say those times | noticed | 4 of 4 |
| The times a restore prints are wrong | noticed | 4 of 4 |
| `--record-lost` ignores the other backups beside it | noticed | 4 of 4 |
| `--record-lost` leaves no gap | not noticed | 4 of 4 |
| A forget does not name the sticks it missed | noticed | 4 of 4 |
| The first connected stick is not told after a forget | noticed | 4 of 4 |
| A list that is begun again starts empty | not noticed | 0 of 4 |

The last one is made good a moment later, by the same command, so it matters only if that is killed in between: `s01_10_kill_9_while_a_record_is_begun_again_brings_nothing_back` is there for it. The three others that the gate's orders do not notice have tests with fixed steps, from S01.10: `a_record_begun_again_does_not_vouch_for_older_backups` and `a_record_with_a_gap_vouches_only_for_backups_with_the_same`.

**Mistakes of the test itself.** Four were found before the review, and none was the program's: it took a stick's old name for the one in use (twice), it forgot a thing that a stick connected since had already named, and in its first form it noticed only one of the first four planted defects.

### Independent verifier, round 1, at `6721c68`: FAIL, two Important findings

It ran the full gate (15 steps, pass) and found no defect in Rikuri.

| Finding | Correction, `252de46` |
| --- | --- |
| I1. The new test failed on macOS: it compared a path with the resolved one that `rikurid` prints | The test resolves it too. Red on the Mac, and on Linux with a temporary folder behind a link; green on both after |
| I2. "No backup whose list was whole was refused" was false: after a restore without a list some are, by design, and the test excused every refusal from then on | The test compares the gaps and excuses only what ADR 0014 §2 names. The sentences here and in the Stage Plan are corrected |

- **Nits, corrected:** the times a restore prints are now checked, to the minute, a dropped check is back (§3), and any failure of the runner itself fails the test. The gap defect it saw missed is now noticed.
- **After it, at `252de46`:** full gate on Ubuntu and the macOS tests, both green ([run](https://github.com/rikuripi/Rikuri-PI/actions/runs/52210508045)).
- [PR 138](https://github.com/rikuripi/Rikuri-PI/pull/138) was merged at that point, before the sentences in the documents were corrected. This record and the Stage Plan were put right in the pull request after it.

**What this does not prove.** ADR 0014 §4 stands as the owner accepted it: a stick that was away when something was forgotten, and is all that is left, cannot know. A restore from it can bring the thing back; it says until when the stick was told, and to forget again what was forgotten later. That is announced, and not refused. Nor does this cover a power cut in the middle (T01.14 has SIGKILL), a real USB stick, or copies outside Rikuri's own restore (T01.15).

### Independent verifier, round 2, corrections only, at `252de46` and `012a75a`: PASS

- I1 and I2 are corrected; macOS and Ubuntu are green on `main` too ([run](https://github.com/rikuripi/Rikuri-PI/actions/runs/52211637879)).
- **For the backlog:** an order runs within seconds, and times are printed to the minute. A restore that printed its own time instead of the time the stick was last told would pass this test. The program prints the right one. "The times are wrong" in the table is a defect in both kinds of times; with only the "last told" one wrong, the gate's orders pass and the long runs notice.

### Risk note: protected paths

- **Stage Plan:** S01.13 is ticked, with a dated note, and the Outcome of E3 is filled in. The kill criterion, gates and order are unchanged.
- **Not touched:** the guard, its policy, CI, the quality scripts, `REVIEW.md` and `AGENTS.md`.

## 5. Close Out

- **Outcome:** E3 held: in random orders, nothing forgotten came back without the restore saying so.
- **Evidence:** §4.
- **Safety:** tests and documents only. No live node, no new package, nothing sent anywhere; all data was made up.
- **Kill criterion:** not met, so revocation and restore stay as they are.
- **Limits used:** one repair cycle; two review rounds, the second on the corrections only.
- **Status:** done.
- **Next:** what the Stage Plan still shows open in Stage 01. E7 (S01.16) waits for S01.09 and the owner's word on packages.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Kills in the middle of a step, in random orders | Not done | The crash matrix kills at every step already, in fixed orders | If one is found that the matrix misses |
| Revoked grants after a restore | Deferred | Nothing honors a grant yet | Before Stage 6 |
| A fixed test, with a clock set minutes apart, that a restore prints the time the stick was last told and not its own | Backlog | A nit of review round 2; the program is right today | With the next change to what a restore says |
