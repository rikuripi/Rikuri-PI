# Build Record — S01.02: linking a statement to the passage behind it

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-26
- **Stage item:** S01.02 (`relation` for sources and spans) and the part of S01.14 that waited for it ([ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §5)
- **Risk tier:** high-risk (canonical state, and a one-way schema upgrade that rebuilds a table). The owner merges.

## 1. Plan — Task Contract

1. **Outcome:** The owner can say which chat, note or exact passage supports, contradicts or qualifies a statement, and get from the statement back to those words.
2. **Scope:** relations with a source or a span at one end. `rikuri-knowledge` (schema version 4), `rikuri-sources` (schema version 2), `rikurid` (commands, check, replay, forget's answer), `rikuri-projection` (the lines on a page), `rikuri-api` and `rikuri-cli` (words only). Not included: `decided_in` (there are no decisions yet); other relation types with a source; `idea` and `artifact`; model-made links; finding a passage again in a later version.
3. **Done when:** a claim shows its evidence, and each piece leads to the stored words; every other pairing is refused; forgetting the chat leaves the claim, marks the evidence as forgotten and lists the claim; a home of the version before upgrades with every row unchanged, also from a backup; crash points, check and replay cover the new ends; the full gate passes; one independent check has no Important finding.
4. **Authority:** the next open item of the Stage Plan. Repository tools, own branch, commits, push and pull request. No new package. An independent check is required.
5. **Limits:** one task; two repair cycles; two review rounds.

**Documents read first** (owner, 2026-12-26: check them before each step). Since the last task: `AGENTS.md` links the [human-centered roadmap](../../doc/Human_Centered_Architecture_Roadmap.md) (advice, no new gate), and the PRD's Writer IDE range now ends at WIDE-013 (product Stage 2). Neither changes the order of Stage 01 or what is built. The roadmap (§3, §4) asks at this point whether one can go from a source to a passage, to a claim and to its correction. The step from passage to claim was missing, ADR 0017 §5 requires it, and the code named it as waiting for S01.02. That is this task.

## 2. Design

**The owner's choice** (decision card, 2026-12-26 23:01 UTC, "Keep them and list them"): a statement stays when the chat it rests on is forgotten. Its evidence then says that the chat was forgotten, and Rikuri lists such statements in the answer to the forget. The other choices were to forget them too, or to keep them and say nothing. Recorded in ADR 0017 §5.

- **One table for all relations.** `rel` gets a span and a source column for each end, and exactly one of the four is set. SQLite cannot change the rules of a table in place, so migration 4 of `rikuri-knowledge` writes it anew, row for row, in the transaction of every migration. A second table for evidence would have needed its own review, correction, regeneration, check and replay.
- **Which ends** each type allows is in the schema and in `RelationType::joins`, and one test compares both with the same table.
- **Whether the evidence exists** is known only to `rikuri-sources`, which depends on `rikuri-knowledge` and not the other way round. So its migration 2 puts a trigger on `rel`: the source exists, is in the same space, and is no more private than the relation. A foreign key was not possible in that direction, and is not needed: a source or span is never deleted.
- **A forgotten source** takes no new link: the command and the check before the commit refuse it. Links that exist stay, and can be reviewed and corrected.
- **Reading.** `claim.show` lists the accepted evidence with its source, and when that was forgotten. The words come from `span.show` and `source.read`, which stay the only way to them. `relation.list` of a source includes its passages.
- **Pages** name evidence by kind and by the ID of the link, never by title or words: those are on the chat's own page only, and go with it. Nor by the chat's ID, which marks a file that may have its words (second defect in §3).

It is a one-way upgrade of the home. Going back needs a backup made before.

## 3. Implement

As in §1. No new command, no new event and no new package.

**Defect found on the way** (in this change): a link asked to be less private than its chat was refused by the trigger, so the owner got `storage_failure` ("try again") and the store's health counted a failure. The command now refuses it as `invalid_request`. Test: `a_link_to_evidence_that_cannot_stand_is_refused`.

**Defect found by the independent check** (in this change): after a chat was forgotten, a claim linked to the whole of it raised a false alarm at the next build. The claim's page had shown the chat's ID, and that ID is how Rikuri looks for files that may still have the forgotten words. So it named its own old page as suspect and said `degraded` until the build after that. If the owner had edited the page, the forget also said that it had not reached everything. A page now shows the link's ID instead, and `relation show` leads from there to the evidence. Test: `a_page_that_names_forgotten_evidence_raises_no_alarm`, in its own commit before the fix, where it fails: with its look at the page's wording left out, at `erased: false` and `still_in: 1`.

**Changes to existing tests:**

- `relation_rules_and_validation`: `cites` and `derived_from` between two claims were `Unsupported` until there were sources. Now they are `Invalid`, since a claim is no evidence. `decided_in` is still `Unsupported`.
- `claim_to_claim_and_source_needing_types_are_classified` tested two functions that are gone. `each_type_joins_only_its_own_kinds_of_ends` replaces it and tries every type with every pair of ends.
- `the_migration_is_recorded…`, `an_older_home_gains_the_tables…`, `an_older_home_gains_sources…`: the new version numbers. The last one also drops the new trigger, which no older home has.
- `every_column_is_immutable_except_the_named_ones`: four more columns.
- `crates/rikuri-knowledge/tests/forget.rs`: a helper has an arm for the two new kinds of end.
- `every_crash_point_of_every_write_recovers_with_one_effect` (sources): one more command. A page's generator is now `rikuri-projection/3`.

## 4. Verify

| Case | Test |
| --- | --- |
| From a claim to the stored words and back, no words in the answers or the history | `a_claim_leads_to_the_words_it_rests_on` |
| The owner's choice; a retry; review and correction afterwards | `what_rests_on_a_forgotten_chat_stays_and_is_listed` |
| Every type with every pair of ends, in code and in the schema | `each_type_joins_only_its_own_kinds_of_ends`, `the_schema_holds_which_ends_are_evidence` |
| Evidence missing, another owner's, or more private | `evidence_must_exist_in_the_same_space_and_be_no_more_private`, `a_link_to_evidence_that_cannot_stand_is_refused` |
| Once per edge, corrected, rebuilt | `evidence_is_an_end_like_any_other` |
| Crash points; a defect in the plan; a changed row | `every_crash_point_of_every_write…`, `a_link_to_evidence_that_differs_from_its_spec_is_refused`, `the_replay_finds_evidence_that_was_swapped` |
| Pages | `evidence_is_named_without_its_words`, `a_page_that_names_forgotten_evidence_raises_no_alarm` |
| Older homes, with chains of corrections and chats | `a_version_3_store_upgrades_with_its_corrections_unchanged`, `a_version_1_store_upgrades…`, `an_older_home_with_relations_and_chats_gains_evidence` |

**T01.12, a real migration through backup, upgrade and restore** (by hand, 2026-12-26, in a cloud container with made-up data). The programs were `main` at `494ced0` and this change, each driven through its own command line:

| Step | Result |
| --- | --- |
| The earlier program makes a home with claims, a corrected relation and two notes, and backs it up | Pass |
| This program opens that home: healthy, knowledge 3 → 4, sources 1 → 2, the same relations, claims, note and history; a link to a passage is made, and the other note forgotten | Pass |
| The earlier program refuses the upgraded home and says why | Pass |
| The home is wiped. This program restores the *earlier* backup: upgraded, healthy, the same records, and the note forgotten since stays forgotten | Pass |
| Wiped again. The earlier program restores its own backup: the way back works | Pass |
| Wiped again. This program restores a backup made after the upgrade: the link is there | Pass |
| The earlier program refuses that newer backup and leaves no home | Pass |

- **Full gate:** PASS, 15 steps, at `143e18c`; again after the repair, at `e6ba6a0`: PASS, 15 steps. Only this record changed after that.
- **macOS and Ubuntu, on the branch before the merge:** [run 52045036925](https://github.com/rikuripi/rikuri-pi/actions/runs/52045036925) at `143e18c`, both jobs green. The final revision runs with the pull request.

### Independent verifier, round 1, at `143e18c`: PASS, no Important finding

- It drove the real programs through its own upgrade, with 20 kills in the middle of it, wrote past the program straight into the store to try the schema's refusals, and tried 11 refusals of the command.
- **Mutants** on the changed lines: 90, of which 66 were caught, 24 did not compile and none survived. The tests of the four packages ran, without those that stop at a crash point.
- **Three nits:** the false alarm (second defect in §3); a claim's page still says "a note" after the forget until the next build, which the README of `rikuri-projection` now says; and what was missing in this record.

### Independent verifier, round 2, at `e6ba6a0`: PASS, no finding

It checked the corrections only, with the programs before and after the fix: the alarm is gone with and without an edit of the owner's and after a restart, and copies of the note's own page are still found and named. Four more mutants, all caught.

**What the fix gives up:** if the owner pastes a chat's words into the page of a claim that is linked to the whole chat, a forget no longer names that page. It was found only by the chat's ID on it, not by the words. For a claim linked to a passage it never was.

### Risk note: protected paths

- **ADR 0017 and ADR 0014:** dated clarifications of what §5 of ADR 0017 already decided, with the owner's choice of 2026-12-26. No decision is changed or removed.
- **Stage Plan:** a note at S01.02, and T01.12 ticked on the drill above. No gate, order or criterion changes. If the drill is judged too weak, unticking it is the whole way back.
- **Not touched:** the guard, its policy, CI, the quality scripts, `REVIEW.md` and `AGENTS.md`.

## 5. Close Out

- **Outcome:** the owner can say which chat, note or passage a statement rests on, and get back to those words. When a chat is forgotten, the statements stay and are listed.
- **Evidence:** the tests and the drill in §4; the full gate at `e6ba6a0`; two independent checks.
- **Safety:** no live node, no new package, nothing sent anywhere. Opening a home upgrades the knowledge schema to version 4 and the sources schema to version 2, and an older build then refuses it. The way back is a backup made before.
- **Limits used:** one repair cycle; two review rounds.
- **Status:** done, waiting for the owner's merge (high-risk).
- **Next:** the next open item of Stage 01.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| `decided_in` | Deferred | There are no decisions to point to yet | With decisions |
| `idea` and `artifact` of S01.02 | Deferred | A separate part of the item | A later task of S01.02 |
| No list of the statements concerned when a forget arrives with a restore | Deferred | The restore has no such answer; `claim show` still marks each | If missed in use |
| Finding a passage again in a later version of a note | Deferred | Not in the scope of ADR 0017 §5 | With re-import of changed notes |
