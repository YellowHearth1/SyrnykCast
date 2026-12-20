# The Lystuvalka messaging protocol in SyrnykCast: specification and threat model

[Українською](MESSENGER-PROTOCOL.uk.md)

Status: **approved by the owner on 13.12.2026** (draft of 8.12.2026, extended 12–13.12.2026). The code is written in
slices from section 8; the document keeps being refined together with the code (В-715). Requirements: В-715…В-732 in
[REQUIREMENTS.md](REQUIREMENTS.md).

Sections 11–15 are additions of 12.12.2026 (В-725…В-732): open chats, large chats, «Share conversation», sticker limits,
built-in apps. The numbering of sections 1–10 is unchanged because other documents refer to it.

Marks in the document: **[checked]**: read in the primary source on 7–12.12.2026, link next to it; **[conclusion]**: our
reasoning or proposal; **[not checked]**: known from memory or secondary sources, to be verified before the code.

## In short, in plain words

- People on a SyrnykCast site and owners of different sites will be able to send each other private messages. Only those
  in the conversation can read them. The site's server only passes sealed «envelopes» and has no key to open them.
- The encryption also resists future quantum computers. We take only ready standards (NIST, IETF) and proven libraries.
  We invent no ciphers of our own.
- No phone number and no e-mail. A person is their key. The key is created on their device, and a copy lies in a
  **recovery file** protected with a password. Without this file and password the account cannot be recovered, and
  nobody, not even the site owner, will «recover» it on request. That way scammers cannot trick someone out of an account.
- The SyrnykCast server does not store messages: it keeps an envelope only until the recipient's device picks it up (14
  days by default). History lives on the devices.
- SyrnykCast has no calls: they will be only in the separate Lystuvalka app.
- **An honest limitation:** in a browser the protection is weaker than in an app. The site that serves the page could in
  theory swap its code and so get the keys. The strongest protection is in the SyrnykCast app, whose code is installed
  separately. The interface says so plainly.
- **Open chats and channels** (section 11). An admin can remove encryption from a chat or channel, but only for new
  messages and after warning everyone. Then the chat can be found and read, and a channel also through RSS or Atom. A
  closed chat can have a public «showcase»: a name, a description and a «Join» button, but not a single message.
- **Large general chats** (section 12). An encrypted group works best up to a few hundred devices: in a group of 10,000
  devices every newcomer would have to download about 36 MiB of keys. So self-hosters' general chats by language are open
  communities with threads, with no member limit, while closed threads stay small.
- **«Share conversation»** (section 13). A member passes old history to a newcomer and chooses what exactly. The newcomer
  sees that each message was really written by its author, and sees if something was left out.
- **Stickers** (section 14): up to 1000 stickers and 1000 emoji per site without slowing the phone down; packs are passed
  on by those who added them, and every file is checked against a signed list. **The calendar** (section 15) works
  offline and reminds from the device itself.
- The most important decisions the owner has to make are gathered in section 9: «Questions for the owner».

## 1. What we build in SyrnykCast, and what only in the separate app

**The main principle (В-724).** These are two separate projects with separate spaces: accounts, data and servers are not
shared. Only the messaging protocol and a similar look of conversations are shared. SyrnykCast gets only the essentials
and what puts little load on the system (В-706); everything else goes to the separate Lystuvalka app.

| Feature | SyrnykCast (now) | Separate Lystuvalka app (later) |
|---|---|---|
| One-to-one conversations and small groups, end-to-end encryption | yes (В-716, В-717) | yes |
| A protocol crate without input/output (`crates/syrnyk-msg`) | yes, this is where we start (В-715) | the same crate |
| Conversation interface (list, conversation, input field, emoji, stickers) | yes, `web/` modules (В-719) | the same modules |
| Storing messages on the server (quota) | **no**: relay only, quota 0 GiB (В-718) | yes, the administrator sets the quota |
| Calls and video calls (MLS + SFrame, RFC 9605) | **no** (В-718) | yes |
| Connecting the Lystuvalka client to one's SyrnykCast site as a separate network; round video messages | later (В-720): the site accepts sign-in from the client | yes: the client shows both networks |
| Sticker packs by subscription, from person to person, recommended by the server | later (В-721…В-723, В-730) | yes |
| Communities with threads, streamer team chats | later (В-725, В-726) | yes |
| Open chats and channels, showcases, RSS and Atom feeds | later (В-732): general chats by language (В-729) and team pages | yes |
| Calendar in a chat | later (В-731): only the built-in calendar | yes, and third-party apps too (section 15) |
| Bridges: a public channel of another platform, a site or RSS become an Atom feed and look like a native channel (С-23, С-30) | no | yes, on the person's own server or their community's |
| A Fediverse (ActivityPub) account in a separate menu: feed, tags, follows, posts; quota and a «no storage on the server» mode (С-31…С-33) | no: SyrnykCast has its own Fediverse link for the channel (В-644, FEDERATION.md) | yes |
| Private messages with people from Mastodon, Misskey and others: without end-to-end encryption, with a permanent reminder and an offer to move to Lystuvalka (С-34) | no | yes |
| Conversation folders | no | yes |

**Two networks in one client (В-720).** A SyrnykCast site owner who has an account in the Lystuvalka network adds their
SyrnykCast site to the Lystuvalka client as a separate network and writes from there to the site's general chat and to the
site owners' messaging (В-716): stickers, emoji, round video messages. The Lystuvalka account and the sign-in to the
SyrnykCast site are separate: the site itself checks that this is its owner, and the Lystuvalka network learns nothing
about the site. How exactly the client signs in to the site is a question for the next version of the specification.

### 1.1. Two compatible profiles of one protocol (the owner's clarification, 13 December 2026)

- **Lystuvalka** is a future separate messenger with federation: a mobile app and a desktop program.
- **Lystuvalka Lite** is a reduced profile of the same protocol that exists only within SyrnykCast. Its purpose is
  messaging between self-hosters: talking, collaborations, an events calendar in private groups.
- Both profiles are the same where they overlap and are compatible with each other. A SyrnykCast site is a Lystuvalka Lite
  instance. Later it will be possible to connect to it from the regular Lystuvalka mobile app and desktop program.
- A person's address in both is `nick@instance`: the instance is the Lystuvalka server or the SyrnykCast site where the
  person has an account.

## 2. Identity without a phone or e-mail

### 2.1. A person's keys [conclusion]

Three levels of keys, from the least often used to the most often:

1. **The identity key** (long-term). A set of three signing keys: **ML-DSA-87** (FIPS 204), **SLH-DSA-SHA2-256s** (FIPS
   205, hash-based: different mathematics from lattices) and **ECDSA P-384** (classical). A signature with the identity key
   is valid only when **all three** signatures pass (the «and» principle, as in the IETF LAMPS composite signatures,
   `draft-ietf-lamps-pq-composite-sigs` rev. 19 of 7.11.2026, not yet an RFC [checked:
   https://datatracker.ietf.org/doc/draft-ietf-lamps-pq-composite-sigs/]). To forge such a signature, all three kinds of
   mathematics must be broken. The identity key is used rarely: to sign a new device's certificate, a name change or a
   device revocation. The slow and large SLH-DSA signature does not get in the way here.
2. **The device key.** Every device (a browser, an app on a phone, an app on a computer) has its own MLS signing key and
   its own key exchange keys. The identity key signs a **device certificate**: «device D belongs to identity I, created at
   such a time». Losing one device does not give away the identity key. The certificate itself is large (the
   SLH-DSA-SHA2-256s signature alone is 29,792 bytes [checked: RFC 9909, size table]), so every node of the MLS tree gets
   only its identifier (a hash), and a device downloads the full certificate once and caches it. Otherwise the tree of a
   group of 10,000 devices would weigh about 390 MiB instead of 36 MiB (section 12.1).
3. **Conversation keys** are managed by MLS (section 3): new ones every epoch, old ones erased.

**The identity identifier** is SHA-384 of the canonical record of the identity's three public keys. The name, nick and
avatar are for display only. This is the same rule as in all of SyrnykCast: a person is a stable identifier, never a name
(AGENTS.md).

### 2.2. A person's address: how to find and add someone [conclusion]

- The address shown is `nick@instance` (for example, `olena@stream.example.ua`). For an address the site returns the
  identity identifier, device certificates and one-time key packages (KeyPackage, RFC 9420). The address itself **proves
  nothing**: only the identity identifier is authentic.
- By default a person is found only on their own site (registered viewers of that site). From other sites, by an invite
  link or a QR code that already contains the identity identifier. Whether to open search across sites is a question for
  the owner.
- The first message from a stranger goes to the **«Requests»** folder without a notification. The conversation opens only
  when the recipient accepts it. That way spam does not reach the person (section 4.4).
- On a SyrnykCast site the messenger identity is bound to the site account (sign-in through Twitch or YouTube, the
  provider's stable identifier). The identity key signs the binding; the server only publishes it and cannot create it
  itself.

### 2.3. Several devices [conclusion]

- A new device is added from an existing one: on the old one, «Add device»; the new one shows a QR code, the old one scans
  it, the identity key signs the new device's certificate, and the devices pass the contact list and history to each other
  directly (encrypted). The server sees only an encrypted stream.
- In every MLS conversation each device is a separate group member. So a «one-to-one» conversation is an MLS group of both
  people's devices, not a separate mechanism. One mechanism for everything means less code and fewer bugs.
- The list of devices is visible in the settings; any device can be revoked. The identity key signs the revocation, and all
  conversations remove that device from their groups.

### 2.4. The recovery file, and why only it

- At creation the app issues a **recovery file**: the identity's private keys, encrypted with the person's password. The
  password is turned into a key with **Argon2id** (RFC 9106), the file is encrypted with **AES-256-GCM** [conclusion;
  verify the Argon2id parameters and the version of the `argon2` library before the code: not checked].
  A quantum computer only halves the strength of symmetric encryption with a 256-bit key (Grover's algorithm), so no
  post-quantum additions are needed here [conclusion].
- Recovery is possible **only** with the file and the password (requirement С-5…С-7 of the Lystuvalka design). The
  administrator has account management tools (block, delete, change the quota), but no way to impersonate a person or
  read their messages. Any «recover through a person» path becomes a target of social engineering: in 2022 attackers
  fooled one messenger's SMS provider and re-registered other people's accounts [checked in the Lystuvalka notes on
  7.12.2026].
- Traps and protection against them [conclusion]:
  - the file is stolen: without the password it is useless; a weak password: Argon2id slows down guessing;
  - the file syncs to a cloud folder: the app recommends a USB stick or a password manager and warns about cloud folders;
  - the file is used: **all of the person's devices** show «The account was recovered on a new device …», and
    conversation partners see that a new device appeared;
  - the file is lost: the identity key lives on in the existing devices; a new file can be made from them.
- In relay mode (В-718) the SyrnykCast server keeps neither history nor contacts. So the file recovers the **identity**,
  and contacts and history come back only from the person's other devices. If there are no other devices, the history is
  lost but the identity is not: conversation partners see that this is the same person.

### 2.5. Checking a conversation partner's key [conclusion]

- **Safety code**: 60 digits (12 groups of 5) computed from both people's identity identifiers, and the same code in a QR.
  Checking means scanning each other's QR in person or comparing the digits over another channel. After the check the
  conversation is marked «Verified».
  How it is computed (slice 6, `syrnyk_msg::SafetyCode`, 18.12.2026): each person gives a half, 30 digits. The first round
  is SHA-384 of a vector with the label `Lystuvalka 1 safety code` and a vector with the identity identifier (48 bytes),
  both with a length prefix per RFC 9420 (2.1.2), as in `RefHash`; then 5199 more rounds of SHA-384 of the previous hash
  and the identifier. The first 30 bytes of the hash are six chunks of 5 bytes; each chunk is a big-endian number modulo
  100,000, five digits with leading zeros. The two halves stand in ascending order, so both people see the same code. The
  QR holds the same 60 digits without spaces; the scanner compares them with its own code, spaces between groups do not
  matter. For another key to give the same half, about 10^30 identity keys would have to be tried, each with 5200 rounds
  [conclusion]. A reference value for identifiers made of bytes 0x01 and 0x02 only is recorded in a test and recomputed
  separately in Python.
- Without a check, «trust on first use» applies: the first identity key seen is remembered. **A change of the identity key**
  (not a device key) is always a visible warning in the conversation, and a verified conversation goes back to «Not
  verified».
- A new device of the conversation partner signed with the same identity key is a quiet line in the conversation, without
  alarm.
- Key transparency can be added later (a log in which the site records every «address → identifier» binding, and clients
  check that the site shows everyone the same). Not in the first version [conclusion].

## 3. Encryption

### 3.1. The standards we rely on

| What | Standard | State |
|---|---|---|
| Key exchange (KEM) | ML-KEM-1024, FIPS 203 | approved 13.08.2024 [checked in the notes] |
| Signatures | ML-DSA-87, FIPS 204; SLH-DSA, FIPS 205 | approved 13.08.2024 [checked in the notes] |
| Hybrid ML-KEM-1024 + P-384 | RFC 10024 (August 2026), group `SecP384r1MLKEM1024` | an RFC, but **only for TLS 1.3** [checked: https://www.rfc-editor.org/rfc/rfc10024.txt] |
| The same hybrid as a KEM for HPKE | `draft-ietf-hpke-pq` rev. 05 (6.07.2026), KEM 0x0051 | a draft [checked: https://datatracker.ietf.org/doc/draft-ietf-hpke-pq/] |
| Groups and conversations | MLS, RFC 9420 | an RFC [not reread in this session] |
| Post-quantum MLS cipher suites | `draft-ietf-mls-pq-ciphersuites` rev. 08 (7.12.2026) | under IESG review [checked: https://datatracker.ietf.org/doc/draft-ietf-mls-pq-ciphersuites/] |
| Combining two MLS groups (classical and post-quantum) | `draft-ietf-mls-combiner` rev. 02 (25.09.2026) | a draft [checked: https://datatracker.ietf.org/doc/draft-ietf-mls-combiner/] |

The events of December 2026 (articles about a quantum algorithm against lattices on 30.11, the ONCD/NSA/CISA statement on
2.12, the Anthropic and OpenAI statement on 5.12) and the advice of NCSC, IBM and CIRG are summarised in the Lystuvalka
notes with links. The conclusion from there: NIST's lattice standards are not broken, but the best practice is **a hybrid
on different mathematics** and the ability to replace an algorithm quickly.

### 3.2. The main finding: there is no standard «hybrid + ML-DSA-87» suite [checked]

The MLS draft rev. 08 (suite table, IANA sections) defines, among others:

| Number | Suite | Key exchange | Message signature |
|---|---|---|---|
| 0x0014 | `MLS_192_MLKEM1024P384_AES256GCM_SHA384_P384` | ML-KEM-1024 + P-384 (hybrid) | P-384 (classical) |
| 0x0017 | `MLS_192_MLKEM1024_AES256GCM_SHA384_P384` | ML-KEM-1024 only | P-384 |
| 0x0022 | `MLS_256_MLKEM1024_AES256GCM_SHA384_MLDSA87` | ML-KEM-1024 only | ML-DSA-87 (post-quantum) |

The draft has no suite where **both** the key exchange is hybrid (ML-KEM-1024 + P-384) **and** the signature is ML-DSA-87.
So the earlier choice «ML-KEM-1024 + P-384, ML-DSA-87 signatures» cannot be expressed with a standard MLS suite. Options
[conclusion]:

- **A. Suite 0x0014.** Conversation content is protected by the hybrid (to read it, both lattices and P-384 must be
  broken). This is the main protection against «record now, decrypt later». Message signatures are classical (P-384), but
  they can be forged only **at the moment of the attack** with an already existing quantum computer: traffic recorded
  today does not suffer from it. The identity key is post-quantum (section 2.1). When a library with the hybrid + ML-DSA
  appears, groups move to the new suite with RFC 9420's ReInit mechanism without losing conversations.
- **B. Suite 0x0022.** Post-quantum signatures right away (exactly CNSA 2.0: ML-KEM-1024 + ML-DSA-87), but the content is
  protected only by lattices, without the classical half. Contradicts the «hybrid on different mathematics» advice.
- **C. Our own suite number from the MLS private range**: KEM 0x0051 (hybrid) + AES-256-GCM + SHA-384 + ML-DSA-87. All
  parts are defined in the same draft; only the combination is new. We invent no ciphers, but it is incompatible with
  other MLS implementations and needs our own cryptography «provider» for the library (section 3.5): more of our own code
  where a mistake costs the most.
- **D. Combining two groups** per `draft-ietf-mls-combiner`: a classical P-384 group (0x0007 from RFC 9420) and a
  post-quantum 0x0022 one, with the post-quantum secret fed into the classical one. A hybrid both for content and for
  signatures, with standard suites only. But the draft is early, no ready Rust implementation was found [not checked in
  detail], and every conversation is twice as heavy.

**Recommendation [conclusion]:** start with **A** (the strongest available standard hybrid for content, a post-quantum
identity key; slice 0 showed that OpenMLS does not have A out of the box yet, section 3.6), and in slice 0 check whether
the library allows **C** without a fork. If it does and passes tests on vectors, move to C before turning it on for people.
The owner decides (question 1).

### 3.3. Cryptographic agility without «downgrade negotiation»

- Every envelope, every key package and every certificate carries a **protocol version number** and a **cipher suite
  number**.
- The protocol crate has a **suite registry**: for each protocol version, the allowed suites. The app and the server
  **reject** any suite outside the registry. There is no «what do you support» negotiation: either the suite is allowed, or
  the message is rejected with the explanation «outdated version, update the app».
- A conversation has exactly one suite. Moving to a new one is a ReInit proposal (RFC 9420): the group continues with new
  keys. Going back to a weaker suite is impossible: the registry no longer contains it.
- Device certificates and the identity key have their own algorithm number; replacing the identity algorithm means a new
  identity key signed by the old one (while the old one is not broken), with a warning to conversation partners.

### 3.4. Room for a third key exchange [conclusion]

MLS can feed an extra secret into the group's key schedule: a **PSK** (RFC 9420, the section on pre-shared keys). A third
key exchange on different mathematics (HQC, as soon as NIST standardises it, or Classic McEliece) fits exactly here: once
every N epochs a device encrypts a fresh secret with this KEM for the other members and proposes it as a PSK. No new
protocol is needed for this, only a new suite number in the registry. `draft-ietf-mls-combiner` works the same way. In the
first version the room is only reserved in the format; the third KEM itself is not turned on.

### 3.5. Rust libraries: what really exists

A public list of primary sources, exact versions, licences, standards and audits found, and separately what we wrote
ourselves: [LYSTUVALKA-SOURCES.md](LYSTUVALKA-SOURCES.md) (В-762). The table below is the state on 8.12.2026; current
versions and audits are on that page.

Versions and licences are from crates.io on 8.12.2026 [checked: `https://crates.io/api/v1/crates/<name>`]. SyrnykCast's
`deny.toml` allows MIT, Apache-2.0, ISC and MPL-2.0, so by licence all the listed ones will pass `cargo deny`
[conclusion: `cargo deny` was not run for them because the dependencies have not been added yet].

| Library | Version | Licence | What it gives | Risks |
|---|---|---|---|---|
| `openmls` | 0.9.2; 0.10.0-rc.1 (23.11.2026) | MIT | MLS; post-quantum suites behind the `draft-ietf-mls-pq-ciphersuites` flag, P-384 and ML-DSA | in the `main` branch (not released yet, PR #2354) the suite numbers already follow draft rev. 08: an old mismatched number was fixed, but they «may still change»; groups from 0.9 and 0.10 are incompatible [checked: CHANGELOG in github.com/openmls/openmls]. Whether any provider implements KEM 0x0051 (the P-384 hybrid) is **not checked**; that is the first task of slice 0. An SRLabs audit, per the notes of 7.12 |
| `openmls_rust_crypto` | 0.6.0 | MIT | an OpenMLS provider on RustCrypto (pure Rust) | depends on `hpke-rs` |
| `openmls_libcrux_crypto` | 0.4.0 | MIT | an OpenMLS provider on libcrux | libcrux is still before 1.0 |
| `hpke-rs` | 0.8.1 | MPL-2.0 | HPKE for OpenMLS | weak file-level copyleft: changes to the library itself are published, our code is not [conclusion] |
| `mls-rs` (AWS) | 0.58.0 | Apache-2.0 or MIT | MLS with pluggable providers | post-quantum suites only ML-KEM-512/768/1024 and ML-KEM-768 + X25519 under private numbers 65001–65003, 65100; **no hybrid with P-384 and no ML-DSA** [checked: `mls-rs-core/src/crypto/cipher_suite.rs`, main branch]. No third-party audit found (notes of 7.12) |
| `mls-rs-crypto-rustcrypto` / `-awslc` | 0.24.0 / 0.28.0 | Apache-2.0 or MIT | providers for mls-rs | — |
| `ml-kem` (RustCrypto) | 0.3.4 | Apache-2.0 or MIT | ML-KEM | no published audit found (notes of 7.12) |
| `ml-dsa` (RustCrypto) | 0.1.2 | Apache-2.0 or MIT | ML-DSA | the same; version 0.1 |
| `slh-dsa` (RustCrypto) | 0.2.0 (3.12.2026) | Apache-2.0 or MIT | SLH-DSA | released a week ago |
| `p384` (RustCrypto) | 0.14.0 | Apache-2.0 or MIT | ECDSA and ECDH on P-384 | — |
| `hpke` | 0.15.2 | MIT or Apache-2.0 | HPKE | post-quantum KEMs in it: not checked |
| `libcrux-ml-kem` / `-ml-dsa` / `-kem` | 0.0.12 / 0.0.12 / 0.0.11 | Apache-2.0 | ML-KEM, ML-DSA, hybrids | partly formally verified; still before 1.0; in 2026 flaws were found in verified code (notes of 7.12) |
| `aws-lc-rs` | 1.19.0 | ISC and Apache-2.0 or ISC | ML-KEM-512/768/1024 | C code inside (aws-lc); ML-KEM is FIPS 140-3 certified (notes of 7.12) |

Do not take: `pqcrypto` (unmaintained, RUSTSEC-2026-0164) and the SPQR code (AGPL-3.0, incompatible with Apache-2.0);
both facts are from the Lystuvalka notes of 7.12.2026.

**What Rust lacks today [conclusion from the table]:** there is no ready MLS library with the ML-KEM-1024 + P-384 hybrid
together with ML-DSA-87; no implementations of `draft-ietf-mls-combiner` were found; no standard provides for SLH-DSA in
MLS (so SLH-DSA is only at the identity key level). Post-quantum libraries are young (0.x), with partial audits.

**Preliminary choice [conclusion]:** OpenMLS with the RustCrypto provider (pure Rust, as AGENTS.md requires), versions
pinned exactly (`=0.x.y`) and `--locked`; `ml-dsa`, `slh-dsa`, `p384` for the identity key. Protection against the
libraries' youth: tests on official vectors (NIST ACVP for ML-KEM, ML-DSA, SLH-DSA; vectors from `draft-ietf-hpke-pq`) and
**cross-checking two independent implementations** (`ml-kem` against `libcrux-ml-kem`) in tests: the same input gives the
same result. `cargo audit` and `cargo deny` are already in `scripts/check.sh` (В-714).

### 3.6. Slice 0: an OpenMLS trial, measured 12.12.2026

**How it was measured.** A temporary crate outside the SyrnykCast workspace (deleted after the trial): `openmls`
0.10.0-rc.2 with the `draft-ietf-mls-pq-ciphersuites` flag, the `openmls_rust_crypto` 0.7.0-rc.2 provider, a `--release`
build. The computer has an old desktop processor; the run had lowered priority while other builds were running (load
13–15), so the times are pessimistic. One run; for the update and commit processing, the median of five. The members were
just added in one commit, so the tree is full of «unmerged» leaves (see the conclusions below). Credentials are plain
(`BasicCredential`), without our certificates.

**Is suite 0x0014 there [checked: a run and the providers' code].**

- `openmls_traits` 0.7.0-rc.2 knows both suite 0x0014 and KEM 0x0051.
- `openmls_rust_crypto` 0.7.0-rc.2 does **not** have 0x0014 in its list of supported suites (the run returned 0x0001,
  0x0002, 0x0003, 0x0007, 0x0010, 0x0011, 0x0015, 0x0016, 0x0017, 0x0020, 0x0021, 0x0022).
- `openmls_libcrux_crypto` 0.5.0-rc.2 implements KEM 0x0051, but suite 0x0014 is turned off: a comment in the code says
  that libcrux does not have ECDSA P-384 yet (`src/crypto.rs`).
- So **option A is not available out of the box today** in any OpenMLS provider. The way [conclusion]: our own provider
  through the public `OpenMlsCrypto` interface, taking KEM 0x0051 from libcrux and the P-384 signature from RustCrypto
  `p384`. This is glue between ready implementations, not new cryptography, and it gives exactly the standard suite 0x0014,
  compatible with other MLS implementations. The check is the vectors from `draft-ietf-hpke-pq` (libcrux already has a test
  for 0x0051 key derivation). The same way also opens option C (KEM 0x0051 + ML-DSA-87): both parts are in libcrux, but the
  suite number is private, and `Ciphersuite` in OpenMLS is a closed list, so a change to OpenMLS cannot be avoided. The
  decision is question 18.

**Sizes and times** (bytes of serialised messages; 1 KiB = 1024 bytes):

| What | 0x0007: P-384, classical | 0x0017: ML-KEM-1024, P-384 signature | 0x0022: ML-KEM-1024, ML-DSA-87 |
|---|---|---|---|
| Key package (KeyPackage) | 555 B | 3,496 B | 15,040 B |
| A message with 100 bytes of text | 285 B | 285 B | 4,809 B |
| 50 members: Welcome for one newcomer | 18.4 KiB | 101.7 KiB | 455.7 KiB |
| 50: key update commit, create | 9.2 KiB, 27 ms | 91.1 KiB, 8.5 ms | 102.4 KiB, 25 ms |
| 50: another member processes this commit | 6.5 ms | 8.0 ms | 18 ms |
| 200 members: Welcome for one newcomer | 68.8 KiB | 370.4 KiB | 1.71 MiB |
| 200: the newcomer processes the Welcome | 269 ms | 321 ms | 153 ms |
| 200: add one, commit | 34.0 KiB, 86 ms | 335.7 KiB, 29 ms | 358.2 KiB, 77 ms |
| 200: key update commit, create | 33.6 KiB, 97 ms | 333.9 KiB, 28 ms | 345.1 KiB, 50 ms |
| 200: process this commit | 7.4 ms | 23 ms | 45 ms |
| 200: remove one, commit | 33.4 KiB, 90 ms | 330.7 KiB, 28 ms | 342.0 KiB, 48 ms |
| 200: add 199 in one commit | 389 ms | 383 ms | 1.75 s |

**Conclusions [conclusion from the measurements]:**

- **Computation does not limit** a group of 200 devices: no action takes longer than a third of a second even on a 2012
  processor under load. Traffic is the limit.
- **Commits after a mass addition are the worst case.** Until the newcomers update their keys, the tree has many
  «unmerged» leaves, and a commit encrypts the secret for almost every member separately: ≈ 1.7 KiB per member (0x0017 at
  200 is 334 KiB). The estimate in 12.1 understated the worst case by half; the table there has been corrected. The best
  case (≈ 29 KiB at 200) comes only after the members have updated their keys; the trial did not measure that. Hence the
  rule: **every newcomer sends a commit updating their keys right after joining**, so the tree returns to short commits.
- In the worst case one commit in a group of 200 devices means ≈ 67 MiB sent out by the site (≈ 340 KiB × 200). The limit
  of 200 devices per group in SyrnykCast (decision 8) remains justified.
- **P-384 in pure Rust is slower than ML-KEM-1024**: a classical commit for 200 members takes 97 ms against 28 ms for the
  post-quantum one. The 0x0014 hybrid will cost roughly the sum of both.
- **ML-DSA-87 is expensive in size:** the key package is 4.3 times larger, the Welcome 4.6 times, every message 4.5 KiB
  more. This confirms choice A (P-384 signatures in messages, a post-quantum identity key) for SyrnykCast.

## 4. Servers

### 4.1. A relay, not a store (В-718)

- Every device has a **mailbox** on its site with a random 256-bit identifier. The site puts envelopes there and gives
  them to the device; the device confirms receipt, and the site **erases** the envelope **at once**.
- An unconfirmed envelope lives up to **14 days** (the site owner's setting, 1–30 days), then is erased; the sender sees
  «not delivered». The mailbox quota is **50 MiB or 2000 envelopes** (a setting); when it is full, new envelopes are
  rejected with an explanation to the sender, old ones are not silently pushed out [conclusion; the numbers are a
  proposal, question 3].
- SyrnykCast is often turned on only for the duration of a stream. So the sending site's outgoing queue keeps an envelope
  for another site until that one comes online (retries with a growing pause, within the same 14 days). After being turned
  on, the site sends out what has accumulated itself.
- Attachments (pictures, stickers) are a separate encrypted file with a random name; its key is only inside the encrypted
  message. It lives by the same rules as an envelope.

### 4.2. Between sites: the Lystuvalka protocol, trimmed to what is needed (В-740) [conclusion]

SyrnykCast sites talk to each other only with the Lystuvalka protocol (В-740): one site key, one transport, one order of
checks for everything that goes from site to site. That way the protocol is first proven in SyrnykCast and then moves to
the separate app. The Fediverse link stays on ActivityPub (В-644, [FEDERATION.md](FEDERATION.md)) with a separate RSA key
and separate code; the two paths do not mix. The site owner can turn off participation in the general chats by language,
the Fediverse link and messaging entirely in the admin panel (В-729).

**The site key.**

- The site key is a composite ML-DSA-87 + P-384 signature (the «and» principle, like the identity key in 2.1, without
  SLH-DSA, because a site signs often). It lies on the server, encrypted like other SyrnykCast keys, and never gets into
  logs. The site key is used rarely: to sign the key document and the **site's working key**. Everyday messages are signed
  by the working key, just as a person's device signs with its own key and not the identity key.
- **The site key document** is `GET /api/v1/lystuvalka/site`: the domain, the site key, the working key with its validity
  period, the protocol version and allowed cipher suites (3.3), the inbox address, the `proxy` mark (4.5), the
  fingerprint of the previous key, the time. Signed with the site key. Other sites download it only through
  `GuardedClient`.
- **Changing the key.** The new key is signed by the old one, so other sites accept it quietly. If the key is lost and
  there is no signature of the new one by the old one, other sites have remembered the first key seen for this domain,
  show the owner a warning in the admin panel, and the checkmark and team marks (below) do not carry over until they are
  confirmed again.
- **An honest limit:** the site key lives on the server, so whoever takes over the server takes the site key too. People's
  keys stay on their devices (2.1), and messages are not exposed by this.

**Done in code (slice 5, the part without storage, 18.12.2026).** `crates/syrnyk-msg/src/site.rs`: the formats are in the
module comment. This slice's decisions [conclusion; the owner may change them]: the algorithm number of the site key is
0x0002 and of the working key 0x0003, in one numbering with the identity key (0x0001), so a person's key is never read as
a site key; the request time window is ±5 minutes, as for the general chats; the working key is valid at most 90 days
from the document; the key document is up to 16 KiB (a real one is ≈ 7.5 KB). A request carries only the sender's
domain, the time and the signature: the recipient rebuilds what was signed from the method, path, `Host` and body that
actually arrived. After a key change the new document carries a handover: the old key's signature over the domain and the
new key; a site that remembered the old key checks it and quietly moves to the new one, and without it warns the owner.
Checks that need storage (the first key seen for a domain, blocked sites, rate limits) are left to the server.

**Transport.**

- Site A sends site B an object with a `POST /api/v1/lystuvalka/inbox` request signed with A's working key. The signature
  covers the method, the path, B's domain, the time and the body hash. The check on B follows the order from
  FEDERATION.md: size and rate limits before parsing; sites from the blocked list (В-736) and those blocked by the owner
  are cut off before any processing; A's key document through `GuardedClient`; the time within a short window; replays are
  rejected.
- What a site forwards (a sticker pack description, a profile card, a showcase, a general chat message, a team
  description) are **signed objects**, not just answers over TLS: any site that got a copy can check the author without
  contacting the source.
- HTTPS through Caddy. Message content is encrypted with MLS and does not depend on TLS; TLS hides metadata from the
  network.
- A site behind a proxy (В-739) connects to others directly, and receives only what does not give other people away (4.5).

**What exactly goes between sites in SyrnykCast** (a trimmed set, В-724, В-706):

| What | Requirement | How |
|---|---|---|
| The owner's sign-in from another site | В-475, В-696 | The owner of site A enters their site's address on site B. B gives a one-time challenge; the owner confirms it in their panel on A (or in an app connected to A); A signs the statement «the owner of A signs in to B, challenge X, valid until T». B checks the signature against A's key document. The identity on B is A's site key, not a name |
| The site profile on clicking a nick | В-697 | B takes A's signed profile card at the moment of the click through `GuardedClient`; if A is off, «the site is not working right now», nothing is made up |
| Stickers and emoji on other sites | В-476, В-730 | A signed pack manifest (14.2), files through `GuardedClient`, hash check, the В-713 check, a cache on B; distribution as in 14.3 |
| Owners' messaging | В-716 | MLS envelopes (sections 3 and 4.1). The owner's identity is bound to the site by signatures of both the identity key and the site key, so the site shows the mark «owner of the site stream.example.ua» |
| General chats by language | В-729 | Decentralised, without a host: below |
| Streamer teams | В-725 | The team description (name, icon, description, member sites with their keys) is signed by the founding site, and each member site signs its participation. The team mark on the stream page appears only when both signatures match, so a team cannot claim a site without its consent. The team chat is an encrypted community (12.3) |
| Checkmarks of verified creators | В-737 | The list (domain, site key, date) is signed with the project key and ships with the program; updates from the project site only if the owner turned them on (off by default). Each site checks the signature itself. The checkmark appears next to the name only when the author's site key is in the list; it is revoked by the next update |
| Blocked sites | В-736 | A list in the repository (domain, site key if known, date, public reason) ships with every version; sites download nothing from the network. It applies on all inputs: transport, general chats, sign-in from another site, stickers, profiles. Blocking is by domain **and** by key: a new domain with the old key and a new key on the old domain are equally blocked. There is no switch to show them; the admin panel shows how many sites are blocked and which |
| The proxy mark | В-739 | The `proxy` field in the signed site key document (4.5) |

**General chats by language without a host (В-729).**

- Every participating site keeps **its own copy** of the open chat of its language. Only site owners can write: the
  message's author is a site, the signature is its working key. The message identifier is the hash of the signed record,
  so the copies on different sites do not diverge or duplicate.
- **How a message spreads:** the author's site sends it to several participating sites, each of them, on seeing something
  new, forwards it to a few more (for example, six random ones) until everyone knows. That way the author's site does not
  have to send hundreds of copies from its home connection itself, and the message arrives in a few forwarding steps.
- **Who the participants are:** a site announces its participation (languages) in its entry in the existing site
  directory (`directory.rs`), and also learns about others from its neighbours. Blocked sites (В-736) and sites blocked by
  the owner receive and pass on nothing.
- **After being turned on** (SyrnykCast often does not run around the clock) a site asks a few neighbours what appeared
  since the time it saw last and fetches what it missed. How many days to keep the copy is a site setting (question 12).
- **Order:** every message carries the author's time and the identifiers of the last few messages they saw. Sites show by
  time, never putting a reply before what it answers. A time more than 5 minutes in the future is rejected.
- **There is no moderation, each moderates for themselves (В-729):** «Don't show» and «Block» block the author's whole site
  for one's own site: its messages are no longer stored, shown or forwarded. Other sites get them from neighbours, so one
  site's decision does not become censorship for all. The word filter and the checks of links (В-712) and files (В-713)
  apply on each site at display time; the unchanged signed record is forwarded, because each site has its own filter.
  Above the chat there is a bold warning that nobody moderates the chat.
- **Protection against flooding:** each site accepts no more than a few messages a minute from one author site and does
  not forward the excess; a site first seen less than a day ago writes in slow mode; a message size limit. Edits and
  deletions are signed records by the same author.
- The site working key in suite A is P-384, a signature of up to 104 bytes; the full composite signature of the site key
  (≈ 4.7 KiB) goes only in the key document, not in every message.

### 4.3. What the server sees and how to reduce it

| What | Recipient's site | Sender's site | Network |
|---|---|---|---|
| Content, attachments, which member exactly wrote | no (encrypted with MLS) | no | no |
| That an envelope arrived in mailbox X, when and of what size | yes | yes, if it is the sender | only that there is a connection (TLS) |
| Whose mailbox X is (the account) | yes | no | no |
| Which site the envelope came from | yes | — | yes (the sites' IP addresses) |
| Which person of site A writes to a person of site B | no, if the sender is not named in the envelope (see below) | yes, it sees which of its people sends | no |
| Contact list, history | no: only on the devices | no | no |

Reduction [conclusion]: the envelope has no open «sender» field (MLS encrypts the sender data inside `PrivateMessage`);
envelope sizes are padded to a few fixed sizes; «read» and «typing» marks are encrypted messages, not requests to the
server; the site keeps no «who to whom» log and does not store IP addresses after delivery. **What cannot be hidden:** the
sender's site knows which of its people sends something and to which site; the time and volume of exchange between two
sites is visible to both sites and the network.

### 4.4. Rate limits and spam protection [conclusion]

- A rate per person and per sending site (for example, 30 envelopes a minute, 1000 a day), and separately for new
  conversations (requests) from strangers: 10 a day.
- Key packages (KeyPackage) are given out no more than once a minute for one «who asks → whom» pair; when the one-time
  ones run out, a spare «last resort» package is given (as in RFC 9420), so an attacker cannot exhaust them.
- A request from a stranger does not notify and shows no pictures until accepted. «Block» and «Report» are in the
  conversation itself. A report forwards to the site owner **only the messages the person chose** (then the owner sees
  them, and the interface warns about it).
- The site owner keeps «Blocked» sites and people for messaging, as in the rest of SyrnykCast.

### 4.5. A site behind a proxy (В-738, В-739)

A site without a public address can work through Cloudflare Tunnel or another proxy that decrypts traffic and sees
visitors' addresses. The streamer agrees to this themselves, but the proxy must learn nothing about other sites and their
people.

- **The mark.** A site behind a proxy writes its name in the public status (`GET /api/v1/status`, the `proxy` field, for
  example `"cloudflare"`; without a proxy, `null`). Done. The site key document (4.2) will get the same field, signed with
  the site key, so the mark cannot be removed on the way; until then other sites read the status.
- **Outgoing connections go directly.** The tunnel accepts only incoming requests. Everything a site behind a proxy sends
  itself (messaging envelopes, general chat messages, sign-in from another site, federation, link preview requests) goes
  from its own connection straight to the other site, not through the proxy. The streamer's browser visiting someone
  else's stream or chat also goes to the other site directly.
- **Incoming to a site behind a proxy: only what does not give people away.** Site B, seeing the `proxy` mark on site A,
  sends it through the proxy only data that is meant for the people of site A anyway:
  - messaging envelopes (they are encrypted with MLS, and the proxy sees only site B as the sender, the size and the time,
    like any network in 4.3);
  - general chat messages by language (В-729), which are public anyway; without the list of site B's members, without
    their addresses and without device data;
  - answers to requests that site A made itself.
  What site B does not send to such a site: lists of its people or subscriptions, IP addresses, presence data («online
  now», «typing») outside encrypted conversations, copies of reports and moderation logs.
- **Check.** Site B reads the `proxy` mark from site A's signed key document once it appears; there is no manual way to
  turn the rule off. The checks of this rule are written together with the transport between sites (slice 5 of the plan,
  section 8).

## 5. Threat model

### 5.1. What we protect

The content of messages and attachments; identity and device keys; the recovery file; the authenticity of the
conversation partner (nobody can pose as them); as far as possible, the «who talks to whom» graph.

### 5.2. Who attacks and what we do

| Attacker | What they can do | What we do | What remains |
|---|---|---|---|
| Someone on the network (an ISP, Wi-Fi, a state) | read and change traffic | TLS through Caddy + end-to-end MLS encryption | it is visible that the device talks to the site, and the volumes |
| «Record now, decrypt later» with a quantum computer | store traffic for years | the ML-KEM-1024 + P-384 hybrid for content; room for a third KEM | in option A message signatures are classical: a threat only once a quantum computer exists, then ReInit |
| Breaking one kind of mathematics (lattices or curves) | read ciphertext of one type | the hybrid, suite agility | breaking both at once is beyond protection |
| A relay site or its owner (curious or malicious) | see metadata, delete or delay envelopes, swap keys at first contact | the server has no keys; the safety code and QR; a warning about an identity key change | the metadata from table 4.3; refusal to deliver |
| **The site that serves the page to the browser** | swap the JavaScript and steal keys from the browser | in the browser, a «weaker protection» mark; the strongest mode is the app; the cryptography module with a checksum | in the browser there is no protection against the owner of that site: a property of the web, not a bug |
| Another user, a spammer | flood with requests, exhaust KeyPackages | «Requests» folders, limits, the last resort package, blocking | — |
| A malicious file (a sticker, a picture) | exploit a flaw in image parsing | a check on the device as in В-713: the real type, size and pixel limits, re-encoding; in the browser, decoding through `createImageBitmap` into a canvas, no SVG | flaws of the browser itself |
| A stolen or seized device | read the history on it | the system screen lock; revoking the device from the others; erasing old MLS keys | the history on the device itself is available to whoever unlocks it |
| A stolen recovery file | take over the identity | password + Argon2id; a notification on all devices | a weak password + a stolen file = losing the identity |
| Social engineering of the administrator | «recover» someone else's account | there is no such action (section 2.4) | — |
| A swapped dependency (supply chain) | plant a backdoor | exact versions, `--locked`, `cargo deny`, `cargo audit`, no git dependencies, cross-tests of two implementations | a new, not yet known backdoor in a pinned version |
| A bug in our parsing code | a crash, reading foreign memory | no `unsafe` in the protocol crate; fuzzing envelope parsing (`cargo-fuzz`, В-714); size limits before parsing | — |

### 5.3. What we do not protect (honestly)

An infected device (spyware sees the screen); screenshots and forwarding by the conversation partner; a person who shows
the messages themselves; availability (a site may not deliver); hiding the fact that a person uses messaging; the metadata
from section 4.3; browser mode against the owner of the site that serves the page.

### 5.4. Addition of 12.12.2026: open chats, history, stickers, apps

| Attacker | What they can do | What we do | What remains |
|---|---|---|---|
| The site hosting an open chat or channel | read everything, delete, not show messages | every message is signed with the author's device key: the host cannot write in someone else's name; copies stay on members' devices | everything open is seen by the server and the world: that is the intent (section 11) |
| Search engines and scrapers | copy open content | without the «web search» switch pages have `noindex`; a warning before opening | `noindex` is only a request to search engines; what was copied does not vanish even when encryption is turned back on |
| Anyone who joined in «instant» mode, including the owner of the hosting site | read the group's new messages | every join is visible to all as a new member; «by application» and «invite only» modes | in «anyone instantly» mode encryption protects from outsiders but not from those who joined (С-27) |
| The site showing a showcase | learn more about the chat than the showcase shows | the showcase has only the name, description, avatar, rules and language; no messages or member list; the application text is sealed for the admins | the site knows that someone applied to or joined this chat (metadata) |
| A dishonest member sharing history | make up, change, skip messages | the author's signature on every message; each author's number and hash of the previous message (section 13.2) | signed history proves to the newcomer who wrote what (MLS does not allow denying authorship anyway) |
| A member flooding history requests | drain others' battery and mobile data | request limits, one responder, «answer only over Wi-Fi» | — |
| A sticker seeder | slip in another file | the hash of every file in the signed manifest | decoder flaws: the limits from 14.1 and the В-713 check |
| A sticker source site | learn who downloads them | the device takes files through its own site or from conversation members | the source sees the site the request came from |
| A malicious built-in app | steal data, track, send it out | an isolated frame, only granted permissions, no network, the developer's signature | the app sees what it was given (the names of this chat's members, its own state) |
| A compromised app developer key | release a malicious update | auto-update only with the same key and no new permissions | malicious code within already granted permissions until noticed |
| Someone inflating a group | overload devices and the site with commits | a limit of 200 devices per MLS group in SyrnykCast; large chats are open (section 12) | — |

## 6. The protocol crate and the conversation interface

### 6.1. The `crates/syrnyk-msg` crate (В-715) [conclusion]

Without input/output, like `syrnyk-core`: bytes and time in, bytes and events out. Inside: the envelope format (TLS
presentation encoding, as in MLS itself, so as not to pull in a second serialiser), the suite registry, identity keys and
device certificates, a wrapper over MLS, the recovery file, the sticker pack format. No `unsafe`. The SyrnykCast server and
the future app call one and the same crate; moving it to a separate repository means moving the folder.

### 6.2. How cryptography gets into the browser: a conflict with the project rules

SyrnykCast's browser code has no dependencies and no build step, and the site's CSP is `script-src 'self'` without
relaxations [checked: `crates/syrnykcast/src/http/mod.rs`]. Browsers' WebCrypto has no post-quantum algorithms, or not
everywhere yet [not checked]. Options [conclusion]:

1. **WebAssembly from the same Rust crate.** One `.wasm` file built from `syrnyk-msg` lies together with the site. But
   running WebAssembly requires `'wasm-unsafe-eval'` in the CSP [not checked in this session]: a CSP relaxation that
   AGENTS.md forbids without the owner's decision. It can be allowed only on conversation pages.
2. **The app only.** Cryptography in the Rust part of the app (Tauri), no conversations in the browser. Breaks В-719
   («the same in a phone browser»).

Recommendation: option 1, only on conversation pages, with a mark of weaker protection in the browser (question 2).

### 6.3. Shared `web/` modules (В-719) [conclusion]

A new folder `web/assets/msg/`: `conversation-list.js` (the list and the «Conversations» and «Requests» folders),
`conversation-view.js` (a conversation), `composer.js` (the input field; it takes the existing `emoji-data.js`,
`own-emoji.js` and the sticker picker from `packs-dialog.js`), `msg-store.js` (local history in the browser's IndexedDB),
`msg-crypto.js` (a bridge to WebAssembly or to the app). The Linux and Android app loads the same modules. On a phone, one
column (list → conversation); on a computer, two. Check: Playwright at phone and computer widths, in Chromium and Firefox.
Every difficult word («safety code», «recovery file», «relay») is in the `glossary.js` dictionary in Ukrainian and English.

## 7. Stickers and sticker packs: requirements for the protocol (В-720…В-723)

- **Pack format:** a manifest (name, author as an identity identifier, list of items: the file's SHA-384, type, size,
  related emoji) and the files. The manifest is signed with the author's identity key; a changed file does not match the
  hash and is rejected. The pack identifier is a permanent random number, and each manifest version has an increasing
  number (clarified on 12.12.2026 in section 14.2: that way pack updates do not change links to it).
- **Allowed files:** WebP or AVIF, static and animated, with the limits from section 14.1 (В-730); PNG is accepted on input
  and re-encoded; SVG is not, as in В-713.
- **From person to person (В-722):** the pack is passed as an ordinary encrypted attachment. The server does not keep it
  longer than delivery. A pack nobody saved disappears forever: the interface warns about this before sending and in the
  pack description.
- **Check on the device:** a received pack passes the same check as an upload to the server in В-713 (the real type by
  content, limits, re-encoding into a clean file). In the app, with a Rust library in a separate restricted process; in the
  browser, decoding by the browser into a canvas and re-encoding.
- **Site sticker packs (В-721, В-723):** the site distributes recommended packs as public files of the same format, signed
  with the site key. Existing SyrnykCast packs (`packs.rs`) are exported to this format.

## 8. Slice plan

Estimates are in five-hour limit windows of one session [conclusion, rough]. Every slice ends with `scripts/check.sh`.

| Slice | What | Estimate | What to check |
|---|---|---|---|
| 0 | ✅ OpenMLS trial on 12.12.2026 (section 3.6): no 0x0014 out of the box; sizes and times measured for 0x0007, 0x0017, 0x0022 with 50 and 200 members | done | remaining: our own provider for 0x0014 and the `draft-ietf-hpke-pq` vectors (slice 1), the `.wasm` size, `cargo deny` and `cargo audit` for the chosen libraries |
| 1 | `syrnyk-msg` on suite 0x0017 (decision 18): the envelope format, the suite registry, the identity key (three signatures), device certificates | 1–2 | NIST ACVP vectors; refusing a suite outside the registry; forging any of the three signatures is rejected; fuzzing envelope parsing |
| 2 | MLS conversations: one-to-one, groups, several devices, revoking a device | 2 | a revoked device does not read new messages; ReInit to a new suite; cross-checking `ml-kem` and `libcrux-ml-kem` |
| 3 | 🟡 The relay on the site: mailboxes, TTL, quotas, limits done on 17.12.2026; «Requests» wait for slice 2 (В-717, В-718) | 1–2 | the envelope is erased after confirmation and after the TTL; mailbox overflow; limits; no content in the database |
| 4 | Browser and app: WebAssembly or the app (by decision), the conversation interface (В-719) | 2–3 | Playwright: two people in Chromium and Firefox, phone and computer; the CSP changed only on conversation pages |
| 5 | 🟡 Between sites: the site key, the key document, signed requests and key handover done on 18.12.2026 (`syrnyk_msg::site`); the outgoing queue, the first key seen and routes come next (В-716; needs В-696) | 2 | a forged signature, a foreign key, a replay, an old time, a private address, a site turned off and on |
| 6 | 🟡 The safety code done on 18.12.2026; the recovery file, adding a device by QR code, the key change warning | 1–2 | a wrong password; notifications on all devices; an identity key change is visible in the conversation |
| 7 | A guide in `docs/guide/`, the glossary, checks with explanations for people | 1 | a newcomer goes through the path alone with the guide |
| 7a | Suite A (0x0014): our own OpenMLS provider or a ready one from OpenMLS; moving conversations 0x0017 → 0x0014 (decision 18) | 1–2 | `draft-ietf-hpke-pq` vectors; ReInit without losing messages; after the move 0x0017 is rejected |
| 8 | An independent review of the protocol code before turning it on for people; the launch condition is suite A (decision 18) | — | the owner decides who and when |
| later | Attachments and sticker packs (В-720…В-723) | 2 | file checks on the device as in В-713 |
| later | Open chats and channels, the showcase, three join modes, RSS and Atom (В-732, section 11) | 2–3 | not a single open message before the warning is shown; old history is not published; `noindex` without the switch; a forged author signature is rejected; feeds pass a validator |
| later | Communities with threads, roles, general chats by language (В-726, В-729, section 12) | 2–3 | a non-admin's commit changing roles is rejected by all; the load of an open community of 10,000 members measured on a site |
| later | «Share conversation» and loading history (В-728, section 13) | 2 | a changed word fails the signature; a gap is visible; «text only» is honoured; not a single «could not decrypt» in a test with a device offline for more than 14 days |
| later | Sticker limits and pack distribution (В-730, section 14) | 2 | 1000 stickers on a weak phone: memory, frames per second, heating; a swapped file is rejected |
| later | The calendar (В-731, section 15) | 2 | reminders without a network and with the site off; exchange with iCalendar |

**Checks for a phone with 4 GiB of memory (В-763)** are added to the slices they touch: client memory while working and in
the background (slices 4 and 6), start time and the time to open a large group (slice 4; a group of 200 devices is the
SyrnykCast limit), the size of protocol messages (slices 2 and 7a; the largest measured is a Welcome for 200 devices,
section 3.6), battery drain in the background (slice 6, once there are background notifications). Numeric limits are set
after the first measurement on an Android emulator with 4 GiB of memory (slice 4) and then checked in every slice; later
on a real phone.

In total about **13–17 windows** to the first working version without stickers, and about **12–15 more windows** for the
additions of 12.12.2026. Until the end of slice 6, messaging is turned off by a switch and marked «experimental».

## 9. Questions for the owner

1. **Cipher suite** (section 3.2): start with A (a hybrid for content, classical message signatures, a post-quantum
   identity key) and move to C if slice 0 shows it can be done without forking the library? Or only B or D right away?
2. **Browser** (section 6.2): allow WebAssembly (`'wasm-unsafe-eval'` in the CSP) only on conversation pages, with a mark of
   weaker protection in the browser? Or messaging only in the app?
3. **How long to keep envelopes:** 14 days and 50 MiB per mailbox by default: is that right?
4. **Finding people:** find a person by `nick@instance` only on their own site, and from other sites only by a link or QR
   code? Or open search across sites?
5. **Who can write:** anyone from the site, through the «Requests» folder, as proposed? Or only those the person added?
6. **A password on the recovery file** is mandatory (recommended)?
7. **Reports:** a person can forward chosen messages to the site owner with a report, and then the owner sees them. Keep it
   that way?
8. **Group size** in SyrnykCast: limit it, for example, to 200 devices (post-quantum keys are large, and every change in a
   group is heavier)?
9. **One identity for all sites:** does a person with accounts on several SyrnykCast sites have one messenger identity
   (recommended) or a separate one on each site?
10. **An independent review** before turning it on for people (slice 8): should we look for third-party reviewers, and
    when?

### Decisions of 8 December 2026 (preliminary, may change)

1. **Cipher suite: A** (0x0014, the ML-KEM-1024 + P-384 hybrid for content, a post-quantum identity key). In slice 0 check
   **C** without forking the library; if it passes tests on vectors, move to C before turning it on for people. D is
   postponed (an early draft, twice heavier conversations), B is not taken (no classical half).
2. **Browser: yes, option 1**: WebAssembly with `'wasm-unsafe-eval'` only on conversation pages, with a mark of weaker
   protection in the browser. The reason: the same features in a phone browser, the app and on a computer (В-719). This is
   the fourth CSP exception, described next to the three existing ones in AGENTS.md; the other pages are unchanged.
3. **Envelopes: 14 days and 50 MiB per mailbox** are the default values, which the site owner changes in the settings.
4. **Finding people:** by `nick@instance` only on their own site; from other sites only by a link or a QR code.
5. **Who can write:** anyone from the site, through the «Requests» folder, with a «my contacts only» switch.
6. **A password on the recovery file is mandatory.**
7. **Reports: yes:** the site owner sees only the messages the person forwarded with a report themselves.
8. **Groups in SyrnykCast: up to 200 devices**; the separate Lystuvalka app may allow more.
9. **One identity for all SyrnykCast sites** by default, with the option to create a separate one for a particular site
   (privacy).
10. **An independent review: yes:** before turning it on for people (slice 8) the protocol is not turned on without a
    third-party review; the specification is opened for review as soon as it is approved.

### New questions of 12 December 2026 (for sections 11–15)

11. **Open chats on a SyrnykCast site:** off by default, the site owner turns them on (recommended; whoever stores open
    content is responsible for it, С-25)?
12. **How long the hosting site keeps open chat history:** 90 days by default, the site owner changes it? The «relay only»
    rule (В-718) concerns encrypted messaging, while an open chat is public, like the site chat.
13. ~~Who hosts the general chats by language~~: decided by the owner (В-729, В-740): there is no host, a copy on every
    participating site, each moderates for themselves (section 4.2).
14. **History for newcomers** in encrypted groups: allowed by default (recommended for groups and teams) or off? The admin
    changes it in any case.
15. **Subscription stickers** (В-721) and free copying of any pack (С-19): can packs that are subscriber-only on the site be
    freely shared in Lystuvalka? Recommendation: yes, because a file once received cannot be closed anyway; a subscription
    gives early access and use in the site chat.
16. **Sticker file limits** for the test: 512 KiB per sticker and 64 KiB per emoji. Which phone to test the «weak» device
    on?
17. **A list of revoked apps:** should Lystuvalka keep a common list of apps that can no longer be trusted (the project
    publishes it, clients turn these apps off)? It is convenient, but becomes one more point of trust.
18. **How to get suite A** (section 3.6): write our own OpenMLS provider that takes the hybrid key exchange from libcrux and
    the P-384 signature from RustCrypto (recommended: a standard suite, compatible with others)? Or take 0x0017 for now
    (ML-KEM-1024 only, without the classical half) and wait until OpenMLS adds 0x0014 itself?

### The owner's decision of 13 December 2026: Fediverse only by choice (В-748…В-750)

- A Fediverse account is not created together with a Lystuvalka account: the person turns it on themselves after an
  explanation behind a question mark. In SyrnykCast all federation is off by default; the site owner turns it on.
- Turning it off deletes the Fediverse account (a `Delete` activity to all followers' servers). The switching rate is
  limited: **[conclusion]** no more than once every 30 days for a person and for a site; the exact number is in the
  Fediverse slice. **[not checked]** After an account is deleted, Mastodon does not let the same name be taken again, and
  other servers keep the old key in cache, so turning it on again with the same name has to be checked before the code.
- Blocking of a domain by other servers is the responsibility of the instance administrator (in SyrnykCast, the site
  owner); after such a block only a new domain helps.

### The owner's decision of 13 December 2026: the list of instances in the app (В-751…В-752)

- The administrator can turn Fediverse off entirely on an instance (off by default).
- The app shows a list of open instances with capability cards: what is on, what is off compared with all of the
  program's features, limits for files, stickers and storage, the registration method, the country and the latency.
- **[conclusion] How to do it without a centre:** every instance publishes a signed capability card
  (`/.well-known/lystuvalka/instance`). An open instance, after starting, announces itself to the seed instances from the
  list that ships with the program (updated with releases, like the blocked list В-736) and to those it knows; instances
  exchange the addresses they know (spreading «from neighbour to neighbour»). The app asks several instances, merges the
  answers and always checks the card on the instance itself over HTTPS. Protection against flooding: an instance gets into
  lists only after a check that it answers on its domain; a rate limit on announcements for one domain; the blocked list.
  A new instance appears in lists within a few minutes.

### The owner's decision of 13 December 2026: moving to another instance (В-755)

- Moving means switching conversations «onto new rails»: conversation partners get a message once, agree, and the
  conversation continues with the new address. The old instance may have closed, so moving does not rely on it.
- **[conclusion] How:** the identity identifier (section 2.1) does not depend on the address. The move message
  (`Moved { from, to, time }`) is signed with the identity key, and the app of the person who moved sends it to every
  contact and every group through the new instance itself, repeating until confirmed. The contact's app checks the
  signature with the known key, shows one message and after consent changes the delivery address; what was not delivered
  to the old address is sent to the new one. In MLS groups leaves refer to the device certificate, not the server, so the
  group continues; only the delivery route changes. Forwarding from the old instance is only an extra, if it works. Abuse:
  confirmation from a second device, a rate limit, the `time` field against resending an old message.
  **[not checked]** Mastodon supports the Fediverse `Move` activity (it moves followers, not posts); verify before the code.

### The owner's decision of 13 December 2026: well-known open source and a light client (В-762…В-763)

- Encryption is a combination of well-known open protocols and libraries (section 3.5), so that everyone sees where the
  code comes from and can rely on proven projects. A public «Where the code comes from» page lists primary sources,
  versions, licences, standards and audits, and separately what we wrote ourselves. Dependencies are updated together with
  the primary sources, security fixes as fast as possible.
- The client and the protocol must work fast on a phone with 4 GiB of memory; limits for memory, start, message size and
  battery are set as numbers and checked.

### The owner's decision of 13 December 2026: a pure Rust client (В-764…В-765)

- The separate Lystuvalka client is pure Rust, without Tauri or WebView. The interface library is chosen by a trial on an
  Android emulator with 4 GiB and on Linux (memory, start, a long feed, the Ukrainian on-screen keyboard, accessibility,
  animated stickers, notifications). The sections of this document about the Tauri app and `sandbox` frames concern
  Lystuvalka Lite in SyrnykCast.

### Decisions of 12 December 2026 (temporary, may change)

11. **Yes:** open chats on the site are off by default; the site owner turns them on.
12. **90 days** by default; the site owner changes it in the settings (from «don't store» to «no limit»).
13. **The owner's answer:** there is no host. The general chats by language are fully decentralised: every site keeps its
    own copy and exchanges messages with other sites; only site owners can write. There are no moderators; everyone hides
    or blocks people themselves, and blocking a person blocks their whole site for one's own site. There is no main person,
    so the general chat is moderated by the program: the word filter and the checks of links and files on each site. Above
    the chat there is a bold warning that nobody moderates it. The site owner can turn off participation in the general
    chats, and also the link with Fediverse and with the messenger entirely. Private and group chats have no filters
    (private conversations); group admins can kick someone or forbid them to write there. This replaces the scheme with a
    hosting site in section 12 for the general chats; spreading messages between sites is to be described in section 12.
14. **Allowed** by default for groups and teams. The one who shares chooses the content types; the admin turns it off.
15. **The owner's answer:** in Lystuvalka all stickers and emoji are free for everyone, with no «premium»; packs from
    SyrnykCast sites are shared freely.
16. **Limits of 512 KiB and 64 KiB** are taken for the test. The owner's answer: all stickers are one size, all emoji are
    one size, every file is downscaled and compressed. The target test device is a phone with 4 GiB of memory (the owner's
    decision of 13.12.2026, В-763): an Android emulator with 4 GiB, later a real phone. The general chats by language have
    no large stickers, only emoji; these chats are not encrypted and have spam protection.
17. **No common project list:** it would be a central point of trust, and SyrnykCast and Lystuvalka have no centre. An app
    developer revokes their version through a signed update channel, and a server owner blocks the app in their server's
    store.

### The owner's decision of 12 December 2026: the protocol is also SyrnykCast's federation (В-740)

The link between SyrnykCast sites (sign-in from another site, stickers on other sites, general chats by language, teams,
owners' messaging, checkmarks of verified creators, the list of blocked sites) goes through this protocol, trimmed to what
is needed. That way the protocol is tested in SyrnykCast before the separate app appears. Fediverse stays on ActivityPub.
Section 4.2 («Between sites») has to be rewritten for this when the federation slice comes.

### Decisions of 12 December 2026, 18 (technical)

- Protocol development (slices 1–7) goes on suite **0x0017** (ML-KEM-1024, P-384 signature), because OpenMLS supports it
  (3.6).
- For people (slice 8) the protocol is turned on **only with the hybrid suite A (0x0014)**. This is a hard launch condition
  next to the independent review.
- Suite A appears in one of two ways: OpenMLS adds it itself, or we write our own provider (KEM 0x0051 from libcrux, the
  P-384 signature from RustCrypto) with a minimal change to OpenMLS. Proposing this change to OpenMLS only with the owner's
  permission, because that is publishing.
- Crypto agility (3.3) must allow the move 0x0017 → 0x0014 without losing conversations (ReInit); after the move the suite
  registry no longer accepts 0x0017.

## 10. What is checked in this specification and what is not

Checked on 8.12.2026 in primary sources: the suite names and numbers in `draft-ietf-mls-pq-ciphersuites-08` and its state
(IESG Evaluation); that RFC 10024 defines `SecP384r1MLKEM1024` only for TLS 1.3; the state of the drafts `hpke-pq`,
`mls-combiner`, `lamps-pq-composite-sigs`, `cfrg-hybrid-kems` (none is an RFC yet); library versions and licences on
crates.io; the OpenMLS changelog on suite numbers; the suites in `mls-rs`; SyrnykCast's CSP and `deny.toml`.

From the Lystuvalka notes (checked there on 7–8.12.2026, not reread here): FIPS 203/204/205, the events of December 2026,
library audits, RUSTSEC-2026-0164, the SPQR licence, SFrame.

Checked on 12.12.2026 in primary sources: the sizes of ML-KEM-1024 (FIPS 203, table 3), the MLKEM1024-P384 hybrid
(`draft-ietf-hpke-pq-05`, KEM 0x0051), ML-DSA-87 (RFC 9881), SLH-DSA-SHA2-256s (RFC 9909); in RFC 9420, that removing a
member costs log(N) encryptions, how external joins work (an «open» group, section 3.3), that a member's signature covers
the `GroupContext` (`FramedContentTBS`); in RFC 9750, that MLS is designed for groups of up to tens of thousands of
members; the abstracts and state of the drafts `mls-partial-02`, `mls-virtual-clients-02`, `mls-targeted-messages-02`,
`mls-ratchet-tree-options-02`, `mls-extensions-11` (none is an RFC yet); that RFC 4287 is Atom and RFC 5545 is iCalendar.

Measured on 12.12.2026 (section 3.6): suite support in `openmls_rust_crypto` 0.7.0-rc.2 and `openmls_libcrux_crypto`
0.5.0-rc.2 (a run and the code), the sizes of KeyPackage, Welcome, commits and messages, commit times for 50 and 200
members (OpenMLS 0.10.0-rc.2, an old processor under load).

Not checked: ReInit and PSK, from memory of RFC 9420; the `'wasm-unsafe-eval'` requirement for WebAssembly; post-quantum
algorithms in WebCrypto; the Argon2id parameters; `noindex` and `X-Robots-Tag` per search engines' documentation; the
RSS 2.0 specification; browser support for `ImageDecoder` and animated AVIF; AVIF decoding in pure Rust; system reminders
in Tauri; whether there are implementations of partial and virtual MLS clients in Rust. The commit and tree sizes in
section 12.1 are our calculation on checked key sizes, not measured numbers. Everything in sections marked [conclusion] is
a draft of decisions, not checked facts.

## 11. Open chats and channels, showcases, RSS and Atom (В-732)

The design is С-25…С-29 in the Lystuvalka notes; in SyrnykCast it is needed for the general chats by language (В-729) and
team pages (В-725). Everything in this section is [conclusion], except where marked separately.

### 11.1. What an open chat is

- An open chat is a log of messages on the chat's **hosting site**, without MLS. The exception is the general chats by
  language (В-729): they have no host, there is a copy on every participating site (section 4.2). A SyrnykCast owner's
  site already keeps such a public chat for viewers, so moderation (the word filter, `display_name_key`, bans, slow mode,
  reports) is taken from there.
- Every message is signed with the author's device key (the same key as in MLS groups; the device certificate leads to the
  identity key, section 2.1). The host can delete or hide a message, but cannot write in someone else's name: devices check
  the signatures.
- A device **fetches** from the host what the person opened, scrolled or asked to save, instead of receiving every message
  in its mailbox. So an open chat for thousands of people does not multiply copies in mailboxes and needs no commits when
  someone comes or goes. What was read stays on the device for offline reading and search (С-16, С-18).
- The host stores the open chat's history: it is public content, like the site chat. The «relay only» rule (В-718)
  concerns encrypted messaging. How long to store it is question 12.
- Whether open chats are allowed on a site is the site owner's decision (С-25); the proposal is off by default (question
  11).
- Before joining, the person sees: «Everyone sees your name and messages here» (С-29). Open chats are marked with an open
  lock everywhere. Whoever does not want to show their main identity can have a separate identity for this site (decision 9
  in section 9).

### 11.2. How to remove encryption: only for new messages

1. The admin presses «Make the chat open» and sees what that means.
2. The admin's device sends an encrypted system message «The chat is open starting from this message» to the MLS group and
   registers the chat on the hosting site as open. Every device checks the admin's rights (section 12.3).
3. Every member sees a warning and a system entry in the conversation: «From this minute everyone sees the messages, and
   the server too». The input field is marked with an open lock; one can leave the chat at once.
4. **A device never sends an open message until it has shown this warning itself.** Messages sent before that stay
   encrypted.
5. The old encrypted history stays only on members' devices: the site gets no keys to it, nothing is published.
6. Encryption can be turned on again: the admin's device creates a new MLS group of the current members (each gets a
   Welcome) and writes «Encryption turned on again» in the conversation. Those who joined while the chat was open get into
   the new group; the admin can remove someone before turning it on. The warning says honestly: open messages may have
   been copied already.

### 11.3. Two search switches (С-26)

- **«Show in Lystuvalka search».** In SyrnykCast, together with the existing site directory: the site signs a short note
  about the chat or showcase and publishes it the same way as the note about a channel
  (`crates/syrnykcast/src/directory.rs`) [checked: the module description]. In the separate app, its server's directory.
- **«Show in web search».** The chat or showcase page without `noindex` and in `sitemap.xml`. Without the switch the page
  has `<meta name="robots" content="noindex">` and the `X-Robots-Tag: noindex` header [not checked in this session against
  search engines' documentation]. Honestly, next to the switch: `noindex` is a request to search engines, not a lock.
- Both are off by default. Channels can be both encrypted and open.

### 11.4. The showcase of an encrypted chat (С-27)

- **What is on the showcase:** the name, description, avatar (checked as in В-713), rules, language, join mode, the group
  identifier and the identity of the admin who signed the showcase. **What is not:** not a single message, no member list;
  the member count only if the admin turns it on, and rounded.
- The showcase is signed with the admin's identity key; the app checks the signature. The hosting site shows it both as a
  web page with an «Open in Lystuvalka» button and as data for the app.
- **Three «Join» modes:**
  - **«Anyone instantly».** An external join from RFC 9420: the newcomer takes the group description from the site
    (GroupInfo with the `external_pub` public key) and adds themselves with a commit; the standard describes this directly
    for an «open» group that one joins without permission [checked: RFC 9420, section 3.3]. Members' devices publish a
    fresh GroupInfo after every epoch change. **An honest limit:** anyone can join, including the owner of the hosting
    site, who has the GroupInfo. Everyone will see their join as a new member, but encryption no longer protects against
    them. Every join is a commit for all, so this mode is only for groups within the limits of section 12.
  - **«By application».** The showcase has an HPKE public key (KEM 0x0051) for applications; only admins' and
    moderators' devices have the private key. An application is an identity identifier, a key package (KeyPackage) and up
    to 280 characters of text, sealed with this key. The site sees only that an application was made, not the text. An
    admin or moderator approves: their device adds the person with a commit and sends a Welcome. Applications from one
    person to one chat no more than once a day.
  - **«Invite only».** A link with a one-time random code (128 bits), a validity period and a number of uses; the site
    stores only the code's hash. A device of an admin or a member with the right to invite adds the person as soon as they
    present the code.
- The newcomer gets history through «Share conversation» (section 13), if the group allows it.
- The owner's idea of a signboard channel is possible too: an open channel where only admins write, with a link to the
  showcase or an invite.

### 11.5. Channels, RSS and Atom (С-28)

- A channel is a chat in which only admins write. An encrypted channel is an MLS group (within the limits of section 12),
  an open one is a log on the hosting site.
- An open channel has the feeds `…/feed.rss` (RSS 2.0 [not checked in this session]) and `…/feed.atom` (Atom, RFC 4287
  [checked: the RFC header]) and a «Copy RSS/Atom address» button. An open chat has a feed only if the admin allowed it.
- The feed has the text (escaped), links to media on the hosting site, the author `nick@instance`, the time and a permanent
  link to the message. No tracking tags and no redirects through counters. `ETag` and `Last-Modified`, the last 50
  entries, so that frequent polling costs little.
- An encrypted channel has no feed, because the site does not know its content. This is said plainly next to the switch.

## 12. Large chats and communities with threads (В-726, В-729)

### 12.1. What a large encrypted group costs

Input data [checked]: the ML-KEM-1024 key and ciphertext are 1568 bytes each (FIPS 203, table 3); the MLKEM1024-P384
hybrid, 1665 bytes each (`draft-ietf-hpke-pq-05`, KEM 0x0051); ML-DSA-87, a 2592-byte key and a 4627-byte signature
(RFC 9881); SLH-DSA-SHA2-256s, a 29,792-byte signature (RFC 9909). Removing a member in a full MLS tree costs log(N)
encryptions (RFC 9420, the section on the key tree), but every member must download, check and store **the full group
state** (the abstract of `draft-ietf-mls-partial-02`). A P-384 key is 97 bytes, an ECDSA P-384 signature up to 104 bytes
[conclusion from the encoding].

Calculation for suite A (0x0014) with a compact certificate in the leaf (section 2.1) [conclusion: calculated from the
structure of RFC 9420, not measured]:

| Devices in the group | Membership change commit, best | Commit, worst (after a mass addition or many removals) | Key tree: the newcomer downloads and every device stores | Sending one commit to all |
|---|---|---|---|---|
| 200 | ≈ 29 KiB | ≈ 0.33 MiB (measured for 0x0017, 3.6) | ≈ 0.7 MiB | ≈ 5.6 MiB |
| 1,000 | ≈ 36 KiB | ≈ 1.7 MiB | ≈ 3.6 MiB | ≈ 35 MiB |
| 10,000 | ≈ 49 KiB | ≈ 17 MiB | ≈ 36 MiB | ≈ 476 MiB |
| 100,000 | ≈ 59 KiB | ≈ 165 MiB | ≈ 362 MiB | ≈ 5.6 GiB |

- The worst column was corrected on 12.12.2026 from the measurement (section 3.6): such a commit encrypts the secret for
  almost every member, ≈ 1.7 KiB per member, not for half of them as first assumed. The sending column counts the best
  case.
- With suite C (ML-DSA-87 signatures) the tree is about three times heavier (≈ 103 MiB for 10,000 devices), and every
  message 4.5 KiB more: a 100-byte text takes ≈ 4.7 KiB instead of ≈ 0.3 KiB. A thousand messages a day in a group of
  10,000 devices means ≈ 45 GiB sent a day instead of ≈ 3 GiB.
- If every leaf carried the full device certificate with an SLH-DSA signature, the tree for 10,000 devices would weigh
  ≈ 390 MiB. So a leaf carries only the certificate hash (section 2.1).
- Computation is cheap (per commit a device does one key decapsulation). What is expensive is traffic, memory and
  **order**: every join and leave is a commit, commits must be applied in one order, and two simultaneous commits conflict,
  so one has to be repeated. In a public chat where someone comes in every minute, that is a commit every minute for every
  device.
- MLS is designed for groups of up to tens of thousands of members [checked: RFC 9750, the section on scale], so a large
  group is possible, but the price from the table falls on a home server and phones.
- IETF's ready answers to this problem are still drafts [checked: abstracts]: **virtual clients**
  (`draft-ietf-mls-virtual-clients-02`: one person's devices are one leaf, so there are 2–3 times fewer leaves) and
  **partial clients** (`draft-ietf-mls-partial-02`: a member who makes no commits does not keep the full tree). Whether
  there are Rust implementations of them is not checked.

### 12.2. Choosing a scheme

| Scheme | Does it solve «one large general chat» | Price | Content protection |
|---|---|---|---|
| One encrypted group for everyone | yes | table 12.1: tens of MiB per newcomer, hundreds of MiB sent on every join | in «anyone instantly» mode, only from those who have not joined |
| A community with threads, each thread an encrypted group | no: a general thread where everyone talks to everyone is still one large group | each thread within 200 devices | yes, within a thread |
| **An open community with threads** | **yes** | a newcomer costs the others nothing; a device takes only what it reads | no: it is a public conversation, and marked as such |

**Decision [conclusion]:**

- **Self-hosters' general chats by language (В-729) are open decentralised chats**, without a member limit: one chat per
  language (there is no muscovite one, see «Region policy» in AGENTS.md), a copy on every participating site, without a
  host and without moderators (clarified in В-729 and В-740; how exactly is in section 4.2). This is honest: in a chat that
  every site owner joins, encryption would not protect from the members (С-27), and an open log needs neither a key tree
  nor commits. Topic threads in the general chats come later, if the owner wants.
- **Streamer teams and private communities (В-725, В-726) are encrypted communities with threads:** each thread is a
  separate MLS group of up to 200 devices (decision 8 in section 9); a thread is joined only by those who chose it.
- If a private community needs one chat for everyone beyond the limit, it becomes open or a channel. We will raise the
  limit when virtual and partial clients become RFCs and appear in the library; in the separate Lystuvalka app the limit
  can be chosen from measurements (the «Communities» slice).

### 12.3. How a community with threads works [conclusion]

- **The community description**: name, rules, list of threads, roles, showcase. It is kept by the **admin group**: a small
  MLS group of only admins' and moderators' devices. Every version of the description is signed with an admin's identity
  key, versions have increasing numbers, and devices do not accept an older one. Members get the description together with
  the showcase or in the «Announcements» thread.
- **A thread** is a separate MLS group (an encrypted community) or a separate log (an open community) with its own join
  mode; by default it is inherited from the community. A person sees the list of threads and joins only the ones they need.
- **Roles** (owner, admin, moderator, member) in an encrypted thread are recorded in an MLS group context extension. The
  draft `draft-ietf-mls-extensions-11` provides standard means for this: the `app_data_dictionary` extension and the
  `AppDataUpdate` proposal [checked: the draft's content, not yet an RFC]. Every device checks the rights in every commit
  itself and rejects a commit in which a non-admin changes roles or membership against the rules.
- **A team chat** (В-725) is a community or a separate group marked as this team's chat in the team description.
- **Commit order:** every encrypted thread has a hosting site that puts commits in one queue. While the host is off, the
  thread's membership cannot change, but messages in the current epoch still arrive: the sender's site puts them in the
  mailboxes on the recipients' sites (section 4). An honest limitation for sites that do not run around the clock.

## 13. «Share conversation» and loading history (В-728)

The design is С-16 and С-17. By the structure of MLS a new member cannot read old messages (that is how forward secrecy is
ensured), and the relay site does not store history (В-718). So history can come only from other members' devices.
Everything in the section is [conclusion], except where marked.

### 13.1. The history package

- **Header:** version, cipher suite, group identifier, range (from–to), which types are passed and which are skipped, who
  shares (identity and device), time.
- **Every message:** the original `FramedContent` from MLS (group identifier, epoch, sender, content), `wire_format` and
  the author's signature from `FramedContentAuthData`.
- **The context of every epoch** (`GroupContext`), because a member's signature covers it too [checked: RFC 9420,
  `FramedContentTBS`]. It contains only hashes and numbers, no content.
- **The authors' device certificates** or their hashes, if the newcomer already has them.
- **What was skipped by type**: placeholders: the message's number, author, type and hash without content. That way the
  chain stays verifiable (13.2).
- **Media:** the file's hash, size, type and key; the files themselves are sent again as encrypted attachments, because the
  relay no longer has them.
- It is passed as an encrypted attachment in a one-to-one conversation between the one who shares and the newcomer. Later,
  targeted messages in the group itself (`draft-ietf-mls-targeted-messages-02` [checked: abstract, not yet an RFC]). Parts
  of 1 MiB; the next one after the previous is confirmed, within the mailbox quota (50 MiB).
- So that the package can be assembled, a device stores each message together with its signature (≈ 0.1 KiB in suite A,
  ≈ 4.5 KiB in suite C).

### 13.2. How the newcomer checks that the history is genuine

1. **Every message:** the newcomer's device rebuilds `FramedContentTBS` and checks the signature with the author's leaf key.
   The group identifier and epoch are inside what is signed, so the one who shares cannot change a single word, make up a
   message or move it from another group.
2. **The author:** leaf key → device certificate → identity key (three signatures, section 2.1) → the safety code, if the
   newcomer has already compared it with the author (2.5). An unknown author is shown as «signature genuine, identity not
   verified».
3. **Completeness:** the content of every message (at the application level, under the signature) contains the author's
   message number in this conversation and the hash of their previous message. A gap in the numbers is shown: «4 of Olena's
   messages are missing». Those skipped by type come as placeholders: «photo not passed». Skipping an author's last
   messages becomes visible as soon as a new message from them arrives with the hash of a previous one the newcomer does
   not have.
4. **An honest limit:** signatures prove the authorship and order of each author's messages, but not that the newcomer was
   given all authors: a member who was left out entirely can be noticed only from the others' replies.

### 13.3. Consent and choice

- The group setting «New members can get history» (the admin turns it on; the default is question 14).
- The one who shares chooses the types (text, photos, video, voice, stickers, files) and how far back (the last N days or
  everything). The newcomer can ask for text only: the sharer's device does that itself.
- Never passed: messages the author deleted; messages before a date the admin set.
- A signed message is proof of authorship for everyone who got the package. MLS does not let one deny authorship before
  group members anyway; «Share conversation» extends that to newcomers. The group interface says plainly when history may
  be passed on.

### 13.4. Loading for those who cleared their cache, and never «could not decrypt»

- **The request:** a device sends a «history request» message to the group (up to message M, no more than N, these types).
  Members only; about the time before their own join, only if the group allows history for newcomers.
- **Who answers:** devices that have this history wait a random 0–10 seconds and stay silent if another has already
  announced an answer; the answer is a package from 13.1. No more than 10 requests an hour from one device; everyone can
  turn on «answer only over Wi-Fi and while charging».
- **No «could not decrypt» (С-16):**
  1. the relay keeps an envelope until all of the recipient's devices confirm it (up to 14 days, section 4.1);
  2. the group's hosting site puts commits in one queue, so devices go through epochs in order;
  3. a device keeps the keys of the last few epochs (for example, 3 epochs or 7 days) for late messages. This is a
     compromise with forward secrecy, and RFC 9420 lets the application choose such a window [not reread in this session];
  4. if a message still cannot be decrypted (the device was offline for more than 14 days, the key is already erased), the
     app shows no error: in the message's place stands «loading from members' devices», and a history request goes out. If
     none of the members online has it right now: «waiting for a member who has this message».
- **Search** goes over the local copy of the whole conversation on the device (С-16): a full-text index in the browser in
  IndexedDB, in the app in a local database.

## 14. Stickers and emoji: limits and pack distribution (В-730)

The design is С-19 and С-20. The limits are preliminary; they have to be checked on a weak phone.

### 14.1. Limits

| | Sticker | Small emoji |
|---|---|---|
| Image size | up to 512×512 | up to 128×128 |
| Animation | up to 10 s, up to 30 frames per second, looped | up to 5 s, up to 30 frames per second |
| Format | WebP or AVIF, static or animated | the same |
| File size (initial limit for the test) [conclusion] | 512 KiB | 64 KiB |
| How many per site | up to 1000 | up to 1000 |

- **Memory [conclusion, calculation]:** one 512×512 RGBA frame is 1 MiB; 300 frames (10 s × 30 frames) are 300 MiB if
  everything is unpacked at once. So animation is decoded **frame by frame**, keeping 2–3 frames in memory for each visible
  sticker. A 128×128 emoji frame is 64 KiB, 150 frames are 9.4 MiB.
- **Display (В-730):** only those visible on screen are animated; the rest are static thumbnails of the first frame (for
  example, 96×96). Thumbnails of a whole pack of 1000 stickers take a few MiB; full files only on demand. Decoding off the
  main thread: in the browser `ImageDecoder` (WebCodecs) or `createImageBitmap` in a Worker [not checked: support in
  Firefox and Safari], in the app a separate Rust thread.
- **No quality loss (В-455):** lossless re-encoding where the source is lossless; the result is compared with the source by
  a number (pixel difference), not by eye.
- **Risk:** AVIF decoding in Rust with the usual `image` library needs the C library dav1d [not checked]. If there is no
  pure Rust option, it is a question for the slice.

### 14.2. A pack and its versions

- The pack identifier is a random 256-bit number the author gives once and for all. Each version's manifest has an
  increasing number and the signature of the author's identity key; devices do not accept an older version (rollback
  protection).
- The manifest has: the name, the author, source addresses (sites), terms of use (В-530), items (hash, type, dimensions,
  duration, frame count, related emoji) and thumbnail hashes.

### 14.3. Distribution: whoever added a pack distributes it

- **A pack link** is the pack identifier, the author's identity identifier and the source addresses. Anyone can copy it for
  free (С-19).
- Whoever added a pack keeps the manifest, the thumbnails and the files already downloaded; the «Save the whole pack»
  switch keeps everything.
- **Where a device gets a file from:** its own cache → members of the conversation where the sticker was sent (an
  encrypted request in the conversation, answered by whoever has it) → the source site **through its own site** (its own
  site makes the request through `GuardedClient`, so the source sees the site, not the person's IP address).
- Every file is checked against the hash in the signed manifest; a swapped one is rejected, and a genuine one goes to the
  check as in В-713.
- **A sticker in a message** is a link (pack and file hash). If this file has not been sent in the conversation yet, it
  goes along with the message itself (up to 512 KiB). That way the recipient sees the sticker even when the source is off.
- Seeding to strangers on the internet, as in torrents, is not in the first version: files are passed only to members of
  shared conversations, so as not to reveal IP addresses.
- «Subscription» packs (В-721) are question 15.

## 15. Built-in apps and the calendar (В-731): only a frame

The design is С-21 and С-22. Details go in a separate specification after this one is approved. Everything in the section
is [conclusion].

### 15.1. What goes where

- **SyrnykCast (Lystuvalka Lite):** only the built-in **Calendar**, which ships with the SyrnykCast code. It is not a
  third-party app: no separate app environment and no new CSP exception beyond the conversation pages are needed.
- **Lystuvalka:** third-party apps, including the verified «Calendar», «Shopping list», «To-do list».

### 15.2. Package, signature and updates

- A package is an archive with a manifest (identifier, name, version, developer key, required permissions, entry page,
  lowest protocol version) and files (HTML, CSS, JavaScript, WebAssembly, pictures). The developer signs the manifest
  together with the hashes of all files with the same composite signature as the identity key (ML-DSA-87 + SLH-DSA +
  P-384).
- **Installing** with a plus button from a link to GitHub or another site, or from one's server's store: the client takes
  the package and signature, shows the developer key fingerprint and the permissions requested, and remembers the key. The
  server's store only distributes files; the client checks the signature.
- **Automatic update** only when the signature is made with the same developer key, the version number is higher and the
  permissions have not grown. Otherwise the person is asked. The previous version can be restored.
- Verified apps come with a list of pinned developer keys and hashes.

### 15.3. Isolation and CSP

- Every app runs in a separate isolated frame: on the web, `iframe sandbox="allow-scripts"` without `allow-same-origin` (an
  opaque origin), in the app a separate WebView. How exactly the frame gets the package files without relaxing the main
  page's CSP is to be decided in the separate specification.
- The app's own CSP: `default-src 'none'`, scripts and styles only from the package, `connect-src 'none'`: no network at
  all.
- The app does not see the main program's keys, messages, contacts, files, cookies or storage. It talks to the program only
  through a narrow set of messages (`postMessage`) within the granted permissions.

### 15.4. Permissions of the first version

- send updates of its state to this chat: the state goes as ordinary encrypted group messages, like webxdc apps in
  DeltaChat; later, `AppDataUpdate` from `draft-ietf-mls-extensions`;
- read the names of this chat's members (without identity identifiers);
- set reminders on this device;
- store its data on the device within a quota.

No network, camera, microphone, location, files or other chats in the first version. New permissions appear only in new
versions of the specification.

### 15.5. The calendar

- Chat events are the calendar state in this chat: every change is a member's encrypted message (it is visible who changed
  it); for each event the last entry by a logical clock wins.
- Import and export: iCalendar (RFC 5545 [checked: the RFC header]).
- **Offline** the calendar reads and changes its copy on the device; changes go out as soon as there is a network (С-18).
- **The device itself sets the reminders** (on Android, system alarms; on Linux, an app timer and desktop notifications),
  so they fire without a network and when the SyrnykCast site is off [not checked: the system facilities in Tauri]. A
  browser does not guarantee reminders with the tab closed; the interface plainly recommends the app.
- **Reminders from the site account in the owner's regular Lystuvalka (В-731):** the owner's client is connected to the site
  as a second network (В-720) and keeps a copy of the calendar, so the owner's phone or computer reminds by itself. The
  site may be off at the moment of the reminder.
