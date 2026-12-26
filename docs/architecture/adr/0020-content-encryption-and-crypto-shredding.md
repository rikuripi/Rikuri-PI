# ADR-0020: Content encryption and crypto-shredding

Status: Accepted by the owner 2026-12-23, by choosing the library (section 6) and merging [PR 103](https://github.com/rikuripi/Rikuri-PI/pull/103). Clarified the same day (section 3, "Where the keys are kept"; section 7, the owner's choice of a key file; section 2, what a retry compares; section 8, the spare key).
Date: 2026-12-23
Owners: Henry Chen (product owner, accepts); Stage 01 implementer
Related requirements/tests: Stage Plan S01.01, S01.12, T01.09, T01.10; Architecture §8, §21, §21.3; [ADR 0002](0002-sqlite-current-state-model.md), [ADR 0004](0004-foundation-threat-model-assumptions.md) rule 8, [ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md) §2

This is the "per-deletion-unit key / crypto-shredding contract" that the plan listed as ADR 0005. That number went to E1 on 2026-10-09.

## Context / problem

Stage 01 imports the owner's real chat history. It must not sit on disk in the clear, and `forget` must make it unreadable, including in places a file delete does not reach, such as an old backup. The ledger is append-only and keeps only references, so the content and its keys are what forgetting acts on.

## Decision drivers

- Forgetting one thing must not require rewriting everything else.
- A crash at any moment leaves content readable or absent, never half there, and never brings back something forgotten.
- A stored row or file that was changed, swapped or relabelled is refused, not trusted.
- Say plainly what forgetting cannot reach.

## Options considered

1. **One data key per deletion unit, wrapped by a space key, wrapped by a master key; ciphertext in files** (chosen).
2. **Encrypt the whole database** (SQLCipher or an encrypted disk): one key for everything, so forgetting one item is an ordinary delete. Still useful under this design against a stolen disk.
3. **One key for all content, delete files to forget**: any surviving copy of the ciphertext stays readable.
4. **A key per content item**: finer than the deletion unit, which is already the smallest thing forgotten together. More keys, no gain.

## Evidence / prototype

[Dependency review](../../build-records/evidence/2026-12-23-s01-01/dependency-review.md): the candidate library reproduces the published XChaCha20-Poly1305 test vector and refuses all 130 single-byte changes to it, built and run with no network. SQLite's behaviour after `forget` is measured by the tests named below.

## Decision

### 1. Keys

- **Cipher:** XChaCha20-Poly1305, as the Stage Plan names. Every encryption takes a fresh random 24-byte nonce from the operating system. At that size random nonces do not collide in practice, so no counter has to survive a crash.
- **Hierarchy:** master key → one key per space ([ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md) §2) → one data key (DEK) per deletion unit → content. Each key is stored only wrapped by the one above. The master key is never stored in the database or beside the content.
- **Binding:** what a key or a content item belongs to (its ID, deletion unit, space, author, privacy class) is authenticated with the ciphertext. Swapping two files, or editing a row to lower its privacy class, makes the content unreadable instead of wrongly labelled.
- The registry records which master key wrapped a space key, as a one-way fingerprint, so a wrong master key is reported as that and not as damage.

### 2. Storage

- Ciphertext is one file per content item under `content/encrypted-blobs/`, owner-only, named by content ID (Architecture §21).
- The registry (keys, nonces, a BLAKE3 hash of the *ciphertext*) is in SQLite, in the same transaction as the state and event that use it.
- **No hash of the plaintext is stored.** It would survive forgetting and let anyone holding a copy confirm that Rikuri once had it. An importer that needs to recognise a repeated file must use a keyed hash held under the unit's key (S01.03). For the same reason the idempotency record of `content.put` leaves the text out of its request hash; a retry's text is compared with the stored content. *Changed for external IDs, 2026-12-23: [ADR 0021](0021-import-identity-and-repeated-imports.md) §3 keeps a keyed mark of a source's external ID under a key derived from the space's key, so that it outlives a forget. No hash of a text or title is stored, keyed or not.*
- **Order on write:** file written and synced first, then the row commits. A crash between leaves an unreferenced ciphertext file, which is wasted space and not a leak; it is listed, not deleted automatically, because an older database put back by hand would make good files look unreferenced.

### 3. Forget

1. In one transaction: the unit's wrapped key is erased, its items' nonces and hashes are erased, and the unit's row stays as the tombstone. From this commit nothing can materialize it, and nothing can be added to it. The schema refuses to turn a tombstone back.
2. After the commit, `purge` clears SQLite's write-ahead log, deletes the ciphertext files and then marks the unit purged. It is safe to repeat; a crash leaves the unit listed as pending until it finishes.

Step 2 matters because SQLite does not overwrite deleted data by default, and its log keeps older copies of a page. The store therefore runs with `secure_delete` on.

**Where the keys are kept (clarification, 2026-12-23).** The independent review showed that `secure_delete` is not enough: when SQLite moves rows between pages it can leave a copy of a key in unused page space, and erasing the row later does not reach that copy. So the wrapped unit keys have a table of their own whose rows never move: they are only appended, all have the same length, and are erased in place by zeroes of that length. The schema enforces each of these, and a unit cannot be marked purged while its key is there. This rests on how SQLite stores rows, not on a documented promise, so the tests count every key's copies in the raw file and must run again whenever the bundled SQLite changes.

A caller may report "forgotten" after step 1, and "erased from this store" only after step 2.

### 4. Backups

A backup made before a forget still holds the wrapped key. That is not solved here: [ADR 0014](0014-backup-restore-and-lasting-forgetting.md) makes a managed restore apply a record of everything forgotten, kept beside the backups, before anything can be read.

### 5. What this does not promise

- Someone with the owner's account while Rikuri runs can read what Rikuri can read (ADR 0004).
- Copies exported outside Rikuri, unmanaged backups, filesystem snapshots, disk blocks freed by deleting a file or emptying the log, and blocks an SSD has retired are out of reach. Using a key found there still needs the master key.
- Titles, IDs, times, authors and file sizes are not encrypted. Text in typed tables, such as concept labels and claims, is not covered by this ADR (forgetting one deletes the row and writes the database file anew, 2026-12-26); full-disk encryption is the answer for a stolen machine.
- Losing the master key loses the content. A spare key (§8) is required before real data is imported.

### 6. Library

**Decided by the owner 2026-12-23** (decision card, "RustCrypto"): RustCrypto `chacha20poly1305` 0.11 with `zeroize`, and `getrandom` directly. The crate reaches the cipher through one small interface, so replacing it later touches one file.

### 7. Where the master key lives

**Decided by the owner 2026-12-23** (decision card, "A private key file"), over a passphrase typed at each start and the computer's keychain, which each need another library and which a headless machine cannot unlock by itself.

- The key is one line of text in `HOME/keys/master.key`, readable only by the owner's account, apart from the database and the content.
- Rikuri makes it, from the operating system's random source, the first time it opens a home that has no protected content. It never replaces one, and never makes a new one for a home that already has protected content: a missing key is reported, so that the owner can put the copy back.
- A file that others can read, or that is not exactly a key, is refused.
- The file is checked at each start, before each new text is stored, and by health. If it goes wrong while Rikuri runs, new content stops; what is stored can still be read, from the key in memory, so that the owner can save it.

What this means: whoever can read the owner's files can read the content, as §5 says. A copy of the whole home holds both the lock and the key, so a backup of Rikuri leaves `keys/` out ([ADR 0014](0014-backup-restore-and-lasting-forgetting.md)) and the owner must keep the spare elsewhere (§8).

### 8. The spare key

The owner asked for it before anything else (decision card, "Spare key first", 2026-12-23), because losing one file lost everything.

- `rikurid key save FILE` writes the master key as readable text with a check value, for paper, a USB stick or a password manager. It is not locked: whoever holds it and the home can read the content. It never overwrites a file and refuses a place inside the home, where both would be lost together.
- `rikurid key check FILE` proves that a spare opens the stored content. `rikurid key restore FILE` does the same and then puts the key file back. A key file already there is moved aside, never deleted.
- These commands work on the files with the daemon stopped. The key is never offered through the daemon's socket, and never printed.
- Health says when content is stored and no spare was ever saved. It cannot know whether the spare still exists.

## Consequences

- Reading any content needs the daemon and the master key. No other tool can open the files.
- Each stored item costs a file sync. A large import pays that per item; measure it with a real export (T01.02).
- Content is encrypted in one piece in memory, so an item has a size limit (64 MiB). Larger media needs a chunked format, which would be a new format version.

## Security / privacy impact

This is the private-data boundary for content at rest and the mechanism behind `forget`. High-risk: the owner merges it.

## Data / migration impact

One new migration component, `content`. `rikuri-storage` turns on `secure_delete` for every connection, which changes no stored format. Since the second slice `rikurid` registers it: a home gains the tables and the key file when it is first opened.

## Rollback or reversal path

Revert the change: the build before it opens the home and leaves the content alone, unreadable to it. After content exists, going back means decrypting and re-storing it. A new cipher is a new format version with old items still readable.

## Follow-up tests

- A forgotten unit cannot materialize, and its wrapped key is found in neither the database file nor its log after `purge`, whatever the order of writes and forgets; a live key is there exactly once.
- Every byte of a stored file, and every bound field, changed alone is refused.
- A crash between file and row, and between forget and purge, recovers as described.
- Through `rikurid`: T01.09 and the crash points of the new commands. With backups: T01.10.
