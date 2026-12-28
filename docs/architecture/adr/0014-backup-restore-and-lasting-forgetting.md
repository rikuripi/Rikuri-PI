# ADR-0014: Backup, restore, and forgetting that lasts

Status: Accepted by the owner 2026-12-25, by merging [PR 128](https://github.com/rikuripi/Rikuri-PI/pull/128). Proposed the same day on those terms: "The owner merging the pull request that adds it accepts it." Changed since, each by a pull request the owner merged: 129, 130, 131 and 134. This line was brought up to date 2026-12-28.
Date: 2026-12-25
Owners: Henry Chen (product owner, accepts); Stage 01 implementer
Related requirements/tests: Stage Plan S01.10, S01.11, S01.12, T01.10, T01.11, T01.12, T01.14, T01.15, E3, F6; Architecture §39; [ADR 0020](0020-content-encryption-and-crypto-shredding.md) §4, §8

## Context / problem

A backup is a photograph. If a chat is forgotten on Tuesday, Monday's photograph still shows it. Forgetting erases the chat's key from the home (ADR 0020), but Monday's backup holds that key too. So a restore must know what was forgotten after the backup was made, and it must know that from somewhere the lost computer did not take with it.

## Decision drivers

- Something forgotten never comes back through Rikuri's own restore, however old the backup.
- If Rikuri cannot know, it says so and stops. It never claims to be safe on a guess.
- A lost computer costs nothing but the time to restore, with one secret to keep: the spare key the owner already has.
- A backup can lie on a USB stick or a cloud drive without telling anyone anything.
- A power cut or a full disk at any moment leaves no backup that only looks good, and no half-made home.
- No new third-party package.

## Options considered

Where to keep what was forgotten:

1. **One record in each backup folder, beside the backups** (chosen). Wherever the backups are, the record is.
2. **Inside each backup only:** an old backup does not know what came later. That is the problem itself.
3. **Beside the spare key:** the owner would have to fetch the spare for every forget, or it goes stale.
4. **Rewriting old backups at each forget:** the strongest, since the key is then really gone from them. It needs every backup connected, changes files that should never change, and fails in the worst way, by damaging the last good copy.

What a backup is:

1. **A plain directory with a sealed manifest** (chosen).
2. **A `tar` file with a JSON manifest,** as the plan's Adopt table names. It needs another package, and gives nothing that a directory does not.

## Decision

### 1. A backup folder

`rikurid backup FOLDER` adds one backup to a folder the owner chooses. Nothing in a folder is ever changed by a later backup, except the record.

```text
FOLDER/
  forgotten.rikuri              the record of what was forgotten
  rikuri-2026-12-25-01MAP1…/    one backup, complete in itself
    database-0001 …             the database, sealed, 16 MiB each
    content-0001 …              the encrypted texts, joined
    manifest.rikuri             what is in it, with lengths, hashes and versions
```

- **Consistent.** The daemon is stopped, and the database is copied by SQLite in memory, so no readable copy ever touches the disk.
- **Sealed.** The database, the manifest and the record are encrypted with a key derived from the master key (XChaCha20-Poly1305, each file bound to what it is and to its backup). Names, titles and labels in the database are as private as the texts. The texts are encrypted already.
- **Without the master key.** The spare key opens a backup. Kept together, a thief has both the safe and its key; the command says so.
- **Restorable.** Every text is decrypted once before the backup is made. One that cannot be read is named and stops the backup, since a restore would refuse it. The owner puts its file back or forgets it.
- **Whole or absent.** It is written under a name ending in `.unfinished`, read back entirely, and only then given its name. The next backup removes what an interrupted one left.

### 2. The record

The record lists the ID of everything ever forgotten, and when it was last written. For a concept or a claim these are the deletion units of each row that went with it, so a restore takes the same rows, also from a backup in which they hung together differently (2026-12-26). IDs say nothing about what a thing was, and even so it is sealed.

- The daemon writes it to every folder it knows, after each forget and at each start. What one folder's record lists reaches the others, and this home: if it still has something that a folder lists as forgotten, because it was restored without a record or because another home with the same key forgot it (§4), it forgets it too.
- **A folder has a name of its own**, in its record. Two sticks used at the same place are two folders.
- **A copy does not stand in for its original**, except as §4 names (corrected 2026-12-25, after the first version). A home recognises a folder only where it left it, and only if the record's file is the very one it wrote (by its change time, which a copy does not keep). A folder that was only moved looks the same as a copy, so Rikuri does not guess: a backup stops and asks. `rikurid backup --same FOLDER` says that it is the folder its record names, wherever it is now; it is refused while another with that name is, or may be, connected at a place where this home knows a folder to be, since one of the two is then a copy. `rikurid backup --copy FOLDER` makes a folder of its own of it, and the other one is still missed. One question too many is better than one folder never told. So it is wherever the home cannot tell: after a restore, for every folder but the one restored from; and after a kill in the moment between writing a record and noting its time.
- A folder that is not connected is **behind**: the answer to the forget lists it, and health stays Degraded and names it until it is told. A place counts as the folder only if its record is there, so an empty mount point is never written to.
- `rikurid backup --drop FOLDER` stops telling a folder that is gone for good. It deletes nothing. Where several were used at one place, it drops none and lists their IDs, and `--drop ID` names one.
- A folder that lost its record cannot be recognised at all. The next backup counts it as a new one, and names the entries the old one may be.
- **Each backup lists what was known to be forgotten when it was made.** If the record is lost, the next backup begins it again with all that the home and those backups know, never empty.
- **A home can have a gap.** If it was restored without a trustworthy record, it cannot know what was forgotten before that. Its records and backups carry the name of that gap, and vouch only for each other.
- **A record says what its home could not know.** A home restored from a folder that was in a drawer does not know what was forgotten between that record's time and the restore. That time goes into every record it writes, and every later restore names it.
- Each record names the other folders, so a home restored from an old backup still knows them, also where the record itself is not trusted.

### 3. Restoring

`rikurid restore BACKUP SPARE` builds the home beside its place, and gives it its name at the end.

1. It refuses if a home, or anything else, is already there. It never merges and never overwrites.
2. It reads the record beside the backup. If that is missing, damaged, made with another key, does not list all that every readable backup beside it knew, or carries another gap than the backup, **it stops**. A backup beside it that cannot be read cannot vouch for the record; the restore goes on and says so.
3. It opens the database and forgets everything the record lists, through the same command, checks and history as the owner's own forget, before a single text file is copied.
4. It copies the texts that remain, checks each against its hash, decrypts each once, and compares the state with the history.
5. It moves the finished home into place, in one step.

`--verify` does all of this in a second place and then throws the result away. It works while a home exists.

`--record-lost` is the owner's explicit way on when the record is gone. What was forgotten after the backup may then be back. The restore says so, and health says so for as long as that home lives. Whatever an old record, or any backup beside it, does list still stays forgotten.

### 4. What this does not promise

- **A record that is only a little old cannot be told from a current one.** Suppose a folder was in a drawer when something was forgotten, and the computer is lost before it was connected again. Then nothing beside the backup knows. A restore therefore always says until when the folder was told, between which times an earlier restore that followed a record left it uncertain, and to forget such things again. After an earlier restore without a record, the restore and health say that.
- **What stays may still name it** (2026-12-26). A concept takes with it only the claims that are about nothing else (owner's choice, [ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md)). A claim about Anna and Bob stays with its words when Anna is forgotten, and so does a kept edit of Bob's page. The answer lists both, so the owner can forget them. If two homes have the same key, a claim about only Anna that was written in the second one is not in the first one's list. The second home then forgets Anna and keeps that claim, about nothing, without a word about it: it does not delete what nobody asked it to.
- **Copies outside a managed restore are out of reach.** Someone with the spare key, an old backup and their own program can read what that backup holds (T01.15). So can someone who opens a hand-made copy of the home. To be rid of it for certain, destroy the old backups.
- **An import can bring something back** if its chat was imported only after the backup was made: the restored home never knew that chat, so it does not recognise it as forgotten.
- **A copy of a backup folder that was never used for a backup is not known, and not told anything.** A restore from it says until when it was. After such a restore the new home knows that folder, and not the one it was copied from.
- **`--same` takes the owner's word.** Said of a copy, it makes Rikuri stop asking for the original. It is refused if the original, with its list, is at any place where this home knows a folder to be, or may be there because that place cannot be read. An original that is not connected, or is at a place this home does not know, cannot be seen. One that lost its list is not recognised either, but a restore from it stops unless `--record-lost` is given.
- **Anything else that changes the record's file** (its permissions, a program that synchronises folders) makes Rikuri ask whether it is the same folder. A folder that is changed after every write, as some synchronising programs do, asks for that each time.
- **Some copies cannot be recognised:** an image of a whole disk, or a copy that keeps the times on a stick whose file system has no change time (FAT, exFAT), if it is then used at the very place of the original. A second stick made with `rikurid backup` has none of these problems.
- **After a restore without a record, older backups in every folder that home writes to need `--record-lost` too.** That is stricter than it has to be where a folder kept its own record.
- **Another Rikuri home cannot share a folder**, unless it has the same master key, and then their records join. To each home, a record that the other wrote looks like a copy: it follows what is listed there, and asks before it writes there.

## Consequences

- Forgetting lasts as long as one folder's record does. Restoring an old backup without it needs a deliberate word.
- A backup takes about as long as reading everything once more.
- Each backup is a full copy. Ten backups take ten times the space. Sharing texts between backups can come later as a new format version.
- The database is held in memory once while it is copied.
- A backup needs the daemon stopped. Backups on a schedule need a way to run beside it.
- Opening a home with a newer program upgrades it. Backing up with the old program first is the way back.

## Security / privacy impact

A new place where private data lies, always encrypted, and the first program path that builds a home from outside files. Everything read from a folder is untrusted until it is opened with the key. No command of the daemon's socket can name a folder, make a backup or restore one. High-risk: the owner merges it.

## Data / migration impact

One new migration component, `backup`, with four small tables: the folders, what other records listed, the times it cannot know about, and which backup the home came from. A home gains them when it is first opened.

## Rollback or reversal path

Revert the change. An older program opens the home and ignores the four tables, but no longer tells the folders what is forgotten. Existing backups can then not be restored until the program is back; they are not changed.

## Follow-up tests

- T01.10 through the real program, and E3 over random orders of writing, forgetting, backing up, disconnecting and restoring.
- SIGKILL and a failing disk before every change that a backup and a restore make (T01.14).
- Every file of a backup changed or missing; a manifest, part or record from elsewhere.
- T01.12, a real migration from backup through upgrade to restore, at the next change of the schema. Done 2026-12-26 ([Build Record](../../build-records/2026-12-26-s01-02-evidence-links.md) §4).
