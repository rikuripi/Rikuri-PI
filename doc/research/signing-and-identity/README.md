# Signing keys and identity options — design note

| Field | Value |
| --- | --- |
| Status | **Research and design options for product Stage 2.** Not a requirement, schedule or gate. The owner chose release-1 answers on 2026-12-18 (§7); the rest stays open. Two small local probes (§6) |
| Date | 2026-12-18 |
| Raised by | Owner, while deciding [interactive books](../interactive-book/README.md) (decision 11, books are signed; open point 1): "Any standard signing key setup or protocol? What identity design options are there?" |
| Builds on | [Interactive books §11](../interactive-book/README.md#11-security-privacy-accessibility-language); [Threat model](../../../docs/security/THREAT_MODEL.md) (signing keys are a secret class with no general model or worker access); PRD §16.1 and Architecture §38.1 (Rikuri Link; own device identity later); [Master Build Sequence](../../Rikuri_Pi_Master_Build_Sequence_v1.1.md) (second-device identity); [ADR 0019](../../../docs/architecture/adr/0019-proposed-sharing-policy-and-collaboration-paths.md) |

## 1. Two questions, not one

1. **Keys.** How is a signing key made, stored, used, rotated and revoked? This is key management.
2. **Identity.** Why should a reader believe that this key speaks for *this* person or organization? This is trust.

A signature alone answers neither. It says that *some* key signed *these bytes*. Everything else comes from how the verifier came to know the key. The tools surveyed below each add that missing step in their own way: OpenSSH with an allowed-signers list (`ssh-keygen -Y verify` needs the signer's identity and that list, and accepts only "successful verification by an authorized signer", per its manual page on this server), Sigstore with a certificate from an identity provider, C2PA with a certificate on a trust list, and the W3C specifications with identifiers and issuers.

**What would be signed in Rikuri's interactive-book design:** (a) a book's manifest, by the approver; (b) a licence or receipt, by the publisher, for the buyer; (c) provenance on images (Content Credentials, to be evaluated later); not in the first release: notebooks and reviews.

## 2. Primitives and containers

**Algorithm.** Ed25519 is the common choice in all the lightweight tools below (OpenSSH, minisign) and is available in the browser's Web Cryptography API. caniuse (read 2026-12-18) shows it supported from Chrome and Edge 137, Firefox 129, Safari 17 and iOS Safari 17. A reader can therefore verify a raw Ed25519 signature on a phone without a library. Choosing it is still an owner decision (§7), because any signature library is a dependency.

**Containers** (how a signature is packaged):

| Container | What it is | Notes |
| --- | --- | --- |
| OpenSSH signatures (`ssh-keygen -Y sign/verify`) | A detached signature over a file, with a *namespace* so it cannot be replayed for another purpose, an allowed-signers list and an optional revocation list | OpenSSH is on most developer machines. Works offline. Used for Git commits and tags |
| minisign | Ed25519, small separate program, signed "trusted comment" | Simple; a separate binary |
| JWS (RFC 7515) / COSE (RFC 9052) | Structured signed objects in JSON and CBOR | Needed if signatures must travel inside a larger structure. C2PA uses COSE |
| X.509 / CMS | Certificates issued by a certificate authority (CA) | The established PKI route; used by C2PA and most code-signing |
| Sigstore bundle | Signature, short-lived certificate and transparency-log proof together | See option B |

## 3. Options for key setup and trust

| Option | How trust is created | Strengths | Costs and limits |
| --- | --- | --- | --- |
| **A. A plain key pair, pinned** (OpenSSH or minisign style) | The author makes an Ed25519 key and publishes the public key (website, node, book page). A verifier pins it on first use, or takes it from a list the user maintains | Simplest. Offline. No third party. Cryptography is not ours to implement | Key loss, rotation and revocation are manual. First-use trust can be fooled. Binds to a key, not to a person |
| **B. Sigstore keyless** | The signer proves an account through OpenID Connect. A certificate authority (Fulcio) issues a short-lived certificate binding that identity to a throwaway key; the signing event is recorded in a public transparency log (Rekor); the private key is discarded after one signature ([Sigstore docs](https://docs.sigstore.dev/about/overview/), read 2026-12-18) | No long-lived key to lose. Public audit of who signed what. A timestamp comes with it. This repository's S00.13 runbook already checks a release with a GitHub build attestation that carries a Sigstore transparency-log entry ([runbook](../../../docs/runbooks/s00-13-admission-probe-linux.md)) | Needs the network when signing. Identity is an account at a provider (an email address), which is **recorded in a public log**; a pen name or privacy-minded author may not want that. Trust rests on Sigstore's operators and on third parties monitoring the log, which Sigstore's own security page says is required. Offline verification from a bundle is likely but **not confirmed here** |
| **C. X.509 certificate from a CA** | A CA vets the holder and issues a certificate; the verifier trusts the CA's root | The established route. Required for Content Credentials: a conforming signer must hold a certificate that traces to the C2PA trust list ([C2PA trust lists](https://opensource.contentauthenticity.org/docs/conformance/trust-lists.md), read 2026-12-18) | Cost, vetting and a vendor relationship. Heavy for an individual writer. Revocation and timestamps need infrastructure (C2PA uses time-stamping authorities for this) |
| **D. W3C identifiers and credentials** | A *decentralized identifier* (DID) names the signer, for example `did:key` (the key itself) or `did:web` (key published at a web domain). A *verifiable credential* (VC) is a signed statement by an issuer about a subject, such as "this publisher issued this licence". Both are W3C Recommendations: DIDs v1.0 (2022) and VC Data Model 2.0 (15 May 2025) | A standard shape for licences, receipts and "approved publisher" statements. No central registry required. Fits the signed licence of decision 11 | More machinery and less mature libraries. The VC spec itself says verifiability "does not imply the truth of claims": it proves who said it, not that it is right. DIDs are optional even for VCs |
| **E. The node holds the key** | The signing key lives on the user's Rikuri node and never reaches a page, a book or a worker. The node signs only after the human approval of decision 13. The public key is published in one of the forms above | Matches the threat model: signing keys are a secret class and a broker performs only scoped operations. Gives one place for rotation and revocation. Pairs with the planned Rikuri Link device identity | Needs the node. Users without one need option A with a local key file. Multi-device use needs the second-device identity work already in the Build Sequence |

Not evaluated here: hardware-held keys (security keys), passkeys as a signing mechanism, PGP, and blockchain-anchored timestamps.

## 4. Who is the signer: identity design options

The signer is the **approver** of decision 13: a person or an organization. Choices that can be combined:

1. **Self-asserted name plus key.** A name, a pen name or an organization name, tied to a key. The reader sees "key K claims to be A. Writer". This is option A with a label. Honest and offline, but nothing stops two people claiming one name.
2. **Account-anchored.** The name is an account the signer controls (email through OIDC, as in option B). Stronger against impersonation, weaker for privacy.
3. **Domain-anchored.** The key is published on a site the publisher controls (`did:web`, or a plain file at a well-known address). Verifiers trust the domain.
4. **Node-anchored.** The identity is the Rikuri node and its owner (option E). A second device, or a successor node, joins through the planned second-device identity.
5. **Organization plus person.** An organization key countersigns a person's approval, so "Acme Press, approved by J. Lee" has two checkable signatures.
6. **Vetted real-world identity.** A CA or similar checks documents (option C). Needed only where a venue or platform demands it.

For *authors and researchers* as people there are separate, existing identifiers and role vocabularies that need no signing:

- **CRediT**, the Contributor Roles Taxonomy, is an ANSI/NISO standard (Z39.104-2022) with 14 roles, among them Conceptualization, Methodology, Software, Validation, Visualization, "Writing – original draft" and "Writing – review & editing" ([CRediT](https://credit.niso.org/), read 2026-12-18). The standard says the roles define *contributorship*, not authorship. A contributor record in a book can use these role names.
- A persistent researcher identifier (ORCID is the common one) can sit beside the name. Not researched here.

## 5. Key lifecycle, whichever option is chosen

| Stage | Rule proposed |
| --- | --- |
| Create | On the node, or in a local tool, never in the browser, a book or a notebook |
| Store | As a secret (threat model): no general model or worker access; use only through a scoped signing operation |
| Use | One signing operation per manifest, after the named approver's confirmation; the confirmation shows the manifest's hash, mode, authorship statement and approver |
| Timestamp | A signature needs a trusted time, or a signer can sign an old manifest later and claim it was earlier. Options: a transparency log (Sigstore), a time-stamping authority (C2PA), or none, stated as a limit |
| Rotate | The old key signs a statement "key B replaces key A"; books signed before keep verifying |
| Revoke | A published revocation list the verifier consults (OpenSSH supports `-r`); it must be distributed, and distribution is the hard part |
| Lose | A pre-registered backup key can announce a replacement; without one, the publisher republishes under a new key and readers are told |
| Compromise | Revoke, re-sign affected books, and treat signatures after the compromise date as suspect |

**Where the check happens.** A book cannot verify itself (interactive books §11). The check belongs to the node or app, or a small separate verifier the reader obtains independently, for example `ssh-keygen -Y verify` or a standalone page that uses the Web Cryptography API. The in-file display stays "signed by X, not verified here".

## 6. Local probes (done, 2026-12-18)

Chromium 158 on a Linux server, and OpenSSH 10.2p1, driven by script. The probe files are not in the repository.

| Question | Result |
| --- | --- |
| Does OpenSSH detached signing and verifying work as described? | **Yes.** A small manifest signed with a fresh Ed25519 key: verify with the right key, identity and namespace passed (exit 0). One changed byte failed ("incorrect signature"). A different namespace failed ("namespace does not match"). A signature checked against an allowed-signers list that lacked the signer failed. `check-novalidate` accepted the same signature, which shows that a signature can be mathematically valid and still untrusted. A revocation list containing the key made verification fail |
| Does the browser's Web Cryptography API do Ed25519 from a `file://` page? | **Yes.** The page was a secure context; key generation, signing and verifying worked (64-byte signature, 32-byte public key); verifying the original passed and a changed message failed |
| Not tried | Verifying an OpenSSH-format signature inside the browser (it wraps the data in an `SSHSIG` structure that a verifier must rebuild); Sigstore offline verification; C2PA; DID and VC libraries; any key storage on the node. Firefox, Safari and phones were not run; their support comes from caniuse |

## 7. Choices for the owner

**Decided 2026-12-18 (owner, Hermes chat), for release 1:**

1. **Identity:** a self-asserted name plus a pinned key. The title page states what was checked ("key pinned, identity not verified"). Anchoring to an account or domain can be added later without invalidating earlier books.
2. **Public log:** opt-in only.
3. **Container:** OpenSSH-format detached signatures, as recommended. PGP (OpenPGP) was considered: it works for detached signatures, but is harder for novices and needs a browser library; it is not the first choice and may be added if asked. Not tested here.
4. **Backup:** the author holds a backup key, kept off the node when one is used.
5. **Timestamp:** a stated limit in release 1; countersigning later for research papers and sold licences.

A Rikuri node is **optional**: with one, it holds the key and signs after the approver confirms; without one, a local key file is used. A reader never needs a node.

**Decided 2026-12-18, the remaining items:**

6. **Algorithm and tooling:** Ed25519, with the OpenSSH tool already on the machine and no new library. The page shows "signed by X, not verified here".
7. **Key distribution and revocation:** pin on first use; fingerprint printed on the title page and the author's own page; a replaced key is announced by the old key; one revocation file at a fixed address, checked by the node or verifier when online.

**Later, stricter options (each adds a check without invalidating earlier books):** in-page checking with the browser's built-in crypto; countersigning with a log or timestamp; publisher key lists the node subscribes to; anchoring to an account or domain; a public log for authors who opt in.

**Still open:** the exact format and location of the revocation file, and how a node subscribes to key lists. Both are design work for the slice that builds signing.

**The original recommendation and questions, kept for the record:**

A minimal path that fits what Stage 2 can build, offered as a recommendation, not a decision:

- **Release 1:** option E where a node exists, option A (a local Ed25519 key file) where it does not. Same signature on the manifest either way. Trust by pinning, with the public key also printed on the title page and published by the publisher. Detached signatures in the OpenSSH format, so that anyone can check a book with a tool already on their computer; or the same bytes in a JWS-style envelope if verification must run in a page. Receipts and licences are signed statements in the same form.
- **Later:** a transparency-log countersignature (option B) for timestamps; credentials in W3C form (option D) if licences must be checked by third parties; X.509 and C2PA (option C) when image credentials are evaluated.

Questions:

1. Is a **self-asserted name plus pinned key** acceptable for release 1, or must the approver's identity be anchored to an account or domain?
2. Is a **public log entry** acceptable for authors who publish under their own name, and unacceptable for pen names? If so, option B is opt-in only.
3. Which **signature container**: OpenSSH-format detached signatures (easy to check with common tools), or JWS (easy to check in a page)? Either is a small dependency decision.
4. Who holds the **backup key** and recovery for a person with one node?
5. Is a **trusted timestamp** required for release 1, or accepted as a stated limit?
