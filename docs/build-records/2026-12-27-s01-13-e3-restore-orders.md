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
