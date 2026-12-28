# ADR-0021: Import identity and repeated imports

Status: Accepted by the owner, on the terms below, by merging the pull requests that added its parts: 114 and 116 (sections 1 to 4), 118 (section 5), 119 (section 6) and 120 (section 7), all merged 2026-12-24 (UTC). This line was brought up to date 2026-12-28; what follows is as it was. Proposed 2026-12-23. The owner decided section 3 the same day (decision card, "Keep it forgotten"). The rest is accepted by the owner merging the pull request that adds it. Corrected 2026-12-24 after an independent review: PR 114 merged an earlier wording, in which one switch brought back every forgotten chat in an export and a message's time only broke ties between equal messages. The owner merging the follow-up pull request accepts the text below. Section 5 was added 2026-12-24 with the command in `rikurid`; the owner merging that pull request accepts it. Section 6 was added 2026-12-24 with the ChatGPT importer, and section 7 with the Markdown importer, on the same terms.
Date: 2026-12-23
Owners: Henry Chen (product owner, accepts); Stage 01 implementer
Related requirements/tests: Stage Plan S01.03, S01.12, T01.01–T01.05, T01.09, T01.16; Architecture §20.1, §20.3.1, §41.7; F2; [ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md) §7, [ADR 0020](0020-content-encryption-and-crypto-shredding.md) §2

This is the "import source identity and re-import idempotency" decision that the plan listed as ADR 0006. That number went to Orchard.

## Context / problem

A ChatGPT export holds every chat, every time. Importing a new one must add what is new and nothing else, and it must say what happened to a chat the owner had forgotten. Recognising a chat needs something that stays the same between exports, and keeping that something must not leak what ADR 0020 protects.

## Decision drivers

- Importing the same export twice changes nothing (F2).
- A chat that grew stays one chat, with its history.
- Forgetting must hold when the next export arrives.
- Nothing readable, and nothing a guess can be tested against without the owner's key, outlives a forget.
- An importer reads untrusted files and must not be able to write.

## Options considered

How to recognise a chat or note:

1. **By the ID its own program gave it** (chosen).
2. **By a hash of its text:** a chat that gained one message is a different chat.
3. **By title:** titles change and repeat.

What to keep to recognise it with:

1. **A keyed fingerprint ("mark") under a key derived from the space's key, and the ID itself encrypted with the source** (chosen).
2. **A keyed hash under the source's own key,** as ADR 0020 §2 wrote. It dies with the source, so a forgotten chat comes back with the next export and has to be forgotten again each time.
3. **Only the encrypted ID.** Every import decrypts every known ID, and it has the same problem as 2.
4. **The ID in the clear.** Readable by anyone with the file, and it stays after a forget. A note's ID is its path, which often says what it is about.

## Decision

### 1. An importer proposes, Rikuri stores

- An importer (`rikuri-import`) gets the bytes of an export and returns candidates. That crate depends on nothing that can reach the database, so a parser cannot write there. That it opens no file and no connection is kept by review, since the Rust standard library could.
- `read` checks every candidate. Only a checked set can be stored, and it is stored in one transaction: all of it or none.
- A refused import has a stable code and a fixed reason, never text from the file.

### 2. What is recognised

- A source is known by its kind and external ID within one space. The schema allows one live source for each.
- **Same original and title as the last version:** nothing is written.
- **Anything else:** a new version of the same source. The bytes are compared with the decrypted last version, so no hash of a text is stored.
- **Messages** have no stored ID of their own. A message is the same one if it follows the same message, has the same role and time, and says the same words. Otherwise it is added. An edited message stands beside the first, and one the new export left out stays (ADR 0017 §7).
- A known source keeps its privacy class. An import that asks for a stricter one is refused, so that the owner does not think something is protected when it is not.

### 3. What was forgotten stays forgotten

**Decided by the owner 2026-12-23** (decision card, "Keep it forgotten"), over letting each new export bring a forgotten chat back.

- An import skips it and says so. Nothing of it is stored.
- The owner can ask for it back by naming that source. It becomes a new source, never less restricted than it was, and the old one stays forgotten. Every other forgotten source in the same export stays forgotten.
- Forgetting is for one space. The same chat can still be imported into another.
- For this the mark stays after a forget. **This changes ADR 0020 §2,** which placed the keyed hash under the unit's key. The external ID itself is erased with the source.

What the mark reveals: with a copy of the home and its master key, someone who already has the chat's own ID can check whether Rikuri once had that chat. It shows neither text, title nor ID. Without the key it cannot be checked against a guess, but it is the same value before and after: someone with only the database can see that a source is one that was forgotten and brought back. A ChatGPT chat ID is random and cannot be guessed. A note's path can be, so for notes this is a real, small trace.

### 4. "Hashes" in the Stage Plan item

S01.03 asks for hashes. They are the keyed mark (identity) and the BLAKE3 hash of each ciphertext that `rikuri-content` already keeps (integrity). A plain hash of the original is not stored, for the reason in ADR 0020 §2.

### 5. How an export reaches the daemon, and what is recorded

- **The client sends the bytes.** `import.run` is followed by the export's files, up to 512 MiB. The daemon opens no path a client names: it may run under its own account, and a client must not be able to use it to read files. A path in an export is only a name.
- **One event for the import, which causes the others.** `import.completed` says which importer ran, the class, the time and the counts. Each new source, external ID, version and message has its own event that names the import as its cause. The replay requires exactly as many of them as the import says, so a lost or an added one is found.
- **The mark is not in the ledger,** which cannot be edited. The ledger says only that a source has an external ID, and in which encrypted item. So the marks can still be erased (see "Rollback").
- **The answer lists what stays forgotten, with the title the export gives it.** Without a title nobody could tell which source to bring back. The titles go to the client only: they are neither stored nor logged.
- **A retry must bring the same export.** No hash of it is kept. Instead, each chat or note of the retry must be stored exactly as it is there, in some version, or be forgotten since, and there must be as many as the first time. Otherwise it is a conflict.
- A refused import names the importer, its stable code and the item's place, in the answer and in the log.

Options not chosen: a path that the daemon opens (above); one request for each chat, which could not be all or nothing; one event that lists everything, which has no bound and would need a second way to check every row.

### 6. ChatGPT's export (S01.04)

OpenAI does not document the format, and it changed in 2026 (several numbered files instead of one). What is here follows public descriptions; the owner's own export is the test of it (T01.02).

- **An older export does not undo a newer one.** If a chat's own update time is earlier than that of the last stored version, the chat is left alone and counted as `older`. The time is read from the stored original, so nothing new is stored. Chats that only the older export has are imported. With the same time, or none, section 2 applies. What is given up: a message that only the older export has, because it was removed from the chat since, is not added. The export's times are believed: a chat with a time far in the future makes every later export of it `older`, which the answer's count shows.
- **A retry of an import that left older chats alone** is compared by their number, not their words, since nothing of them was stored. So another export under the same key can get the first answer instead of a conflict, if as many of its chats are older and all the others are stored or forgotten since. Nothing is written then; to import that export, give it a key of its own.
- **All branches are messages,** also those of an edited question. They are ordered by their time and ID, not by their place in the file. Times are milliseconds, rounded from the export's seconds.
- **What is left out is counted, not hidden.** The answer has `left_out`, for the whole export: `files` (pictures, sound and other files), `hidden` (what ChatGPT itself does not show, the model's working, and the custom instructions repeated in each chat) and `unknown` (messages or parts this importer cannot read). The stored original of the chat still has all of it but the files themselves.
- **A chat of another shape refuses the whole export** (`unsupported_format`, with the chat's number). A message that cannot be read does not: it is counted as `unknown`. If more than half of an export's messages are such, the format has changed, and the export is refused.
- **The client sends JSON files, not the zip.** Several files are one import. Reading a zip needs a new third-party package, which is the owner's choice; until then the export is unpacked first.

Not chosen: storing the update time in a new column (a migration for something the original already says); making an old export a new version, as before (importing two exports in turn would add a version each time); refusing an export for one strange message (one new kind of message would then stop every import).

### 7. Folders of notes, such as an Obsidian vault (S01.05)

- **A note is known by the name of its folder and its path in it,** such as `Home/Plans/Garden.md`. Notes have no ID of their own, and Rikuri does not write one into the owner's files. So:
  - The same vault is recognised wherever it lies, also on another machine, as long as its folder has the same name.
  - Two vaults with the same paths stay apart by the names of their folders. If those are the same too, `--vault NAME` gives one of them another name. Without it, the notes that have the same path in both would be taken for versions of one note: nothing is lost, but the history of the two is mixed.
  - A renamed vault keeps its history with `--vault OLD-NAME`. Without it, every note is imported again as a new source.
  - A note that was moved or renamed is a new source, and the old one stays. **So a forgotten note comes back if it was moved or renamed in the vault.**
- **A note is kept byte for byte,** with its links, its frontmatter and its line ends. That is all of its text, so nothing is `left_out`. Its title is its path without the ending, since names repeat in a vault, and the list of forgotten notes has only titles.
- **The client reads the folder** and sends its `.md` and `.markdown` files. It passes over what is hidden, such as `.obsidian`, `.trash` and `.git`. It follows no symbolic link inside the folder, so that one cannot bring in files from elsewhere. It says how many links and other files it did not send.
- **One note that is not UTF-8 text refuses the whole import** (`malformed`), and the client says which note it is. Nothing could show such a note, and the owner can save it again as UTF-8.
- **An older copy of a vault, imported later, becomes the last version,** because a note does not say when it was changed. The earlier versions stay.
- A note that left the vault stays in Rikuri, as a chat that left an export does. Forgetting is a step of its own.

Not chosen: an ID written into the frontmatter (it changes the owner's files, which stay theirs, Architecture §20.3); a name that must be given every time (one mistake in typing it imports everything again); following a moved note by its text (two notes can say the same, and an empty one says nothing); storing links and properties as rows (nothing reads them yet, and they can be read from the stored notes when S01.07 or S01.08 needs them, so no Markdown or YAML package was added); sending the time a file was changed (copying or syncing a vault changes it).

## Consequences

- The daemon answers nothing else while an import runs, and holds the whole export in memory.
- Because the ledger does not hold the marks, the replay cannot tell that one was altered by another program that edits the database file. The next import then takes that chat for a new one, also if it had been forgotten.
- A retry is refused as a conflict, although it brings the same export, if a chat its first run skipped as forgotten was since brought back with other words. Nothing is written then.
- The same holds for a chat its first run skipped as older, if a version without a time was stored since.
- For a chat that is forgotten when the retry comes, only its presence is compared, since its words are gone.

- Each imported source costs one more small encrypted file, for its ID.
- A program that gives a chat a new ID in a later export makes a new source. Nothing merges the two.
- A path is compared byte by byte. If another system writes the same name with other characters (é as one or as two, for example), the note is a new source. Making them equal needs another package.
- An older export imported after a newer one becomes the latest version if its importer cannot tell the time of a chat. ChatGPT's can (section 6); Markdown's cannot (section 7).
- Changing the space's key would orphan every mark. No key change exists yet; when it does (ADR 0020, S01.10), it must rewrite them.
- A message whose time a later export writes differently is another message. An importer must therefore read times the same way every time. The same holds for what it leaves out: if a later version of the importer kept a message that this one leaves out, the messages after it would be added again.
- Two messages that are the same in every way, time included, with different replies, can be matched the wrong way round if a later export lists them in another order. The replies are then stored twice.

## Security / privacy impact

High-risk: private data, and a trace that outlives a forget. Controls: the mark is keyed, separate for each space and bound to the kind; what it points at is compared with the encrypted ID before anything is added to it.

## Data / migration impact

One new component, `imports`, with one table. `rikurid` registers it since 2026-12-24, so every home it opens gains the empty table, and version 1 is frozen. After its first import a home is one-way: an earlier build does not know the events and refuses to write there.

## Rollback or reversal path

Before anything is imported: revert. To give up section 3 later, erase the marks of forgotten sources in a migration; from then on they come back with the next import.

## Follow-up tests

- A real export imported twice (T01.02), with S01.04.
- With backups: a restore keeps the marks, and a forget made after the backup is applied before the next import (T01.10).
