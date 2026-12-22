# The directory

The directory tells every node which relays exist, what they may be used for and which keys they have. This file defines the directory documents, their signatures and the messages that carry them. The crate `caligo-netdoc` implements the documents, `caligo-dirauth` and the relay's DirCache role serve them, and `scripts/xc xtask consensus` makes the day-1 set.

Other files own what the documents refer to:

| Subject | File |
|---|---|
| Composite keys and signatures, the identity fingerprint, the label scheme | `link.md`, section Identity fingerprint; `handshake.md`, section Labels |
| The onion key and its use | `handshake.md` |
| Relay message header, command numbers, stream ids, END reasons | `wire.md` |
| Region class numbers, families, weight caps, pool minimums, which relay a client picks | `path.md` |
| The service hub protocol, the ticket key's use, the meeting-relay draw | `hub.md` |

## Status of this version

Day 1 has no voting. One static consensus is signed offline and served as it is. Parts of this file therefore hold only under the test network root; section Test network root lists all of them. Everything else is meant for the public network too.

Voting, descriptors in use, the network-root chain, the issuer directory, the transparency log, diffs and rollback protection come in M1a or later. Where this file names one of them, it is to keep a number or a name free, and it says so.

## Document format

All documents are text with one canonical form. Two parsers that disagree about a document would split the network, so a reader accepts exactly what this file describes and refuses everything else.

1. A document is ASCII: bytes 0x20 to 0x7E and LF. No CR, no tab, no byte-order mark.
2. Every line ends with LF and has at most 512 bytes, LF included. The last line has its LF too.
3. A line is a keyword and its fields, with exactly one space between them. There is no space at either end, no empty line and no empty field. An absent optional field is the single character `-`.
4. The first line is the document's label and version: `caligo-<name> <version>`. A reader refuses a version it does not know.
5. Lines come in the order that the document's table gives. A keyword that the table does not name is refused. The only tolerance is an unknown `param` name, which is skipped.
6. A number is decimal, without sign and without leading zeros. Times are u64 Unix seconds.
7. Binary data is base64url without padding (RFC 4648 section 5). Unused bits of the last character must be zero. 16 bytes give 22 characters, 32 bytes give 43.
8. Binary data longer than 32 bytes is a *block*: lines with the keyword `b` and one field. Each line but the last carries exactly 360 bytes (480 characters), and the last carries the rest, at least 1 byte. The length of a block is always fixed by the line before it, so a reader never sizes anything from the block itself. A composite public key (1,984 bytes) takes 6 lines and a composite signature (3,373 bytes) takes 10.
9. A count line is followed by exactly that many items. A reader checks the count against the limit in the table before it allocates, and allocates as items arrive.
10. Lists are sorted, ascending, by the bytes of the decoded value for binary data and by ASCII for names, and have no duplicates. The reader checks this.
11. An IPv4 address with port is `a.b.c.d:port`. An IPv6 address with port is `[address]:port`, the address in the form of RFC 5952 and never IPv4-mapped. Ports are 1 to 65535. An address that `wire.md`, section Conventions, refuses in an address-and-port field, such as `0.0.0.0` or `[::1]`, is refused here too, because no EXTEND could name it.

**Digests.** The digest of a document is the SHA-256 of all its bytes. Its first line is the label and the version that every hashed message must start with.

**Limits.** A consensus and a microdescriptor set have at most 4 MiB each, a studio record 16 KiB, a descriptor 32 KiB, a network root and a fallback list 64 KiB. A reader checks the limit before it reads.

## Time

*Now*, in this file and wherever another spec points here, is a node's own system clock in Unix seconds (`UnixTime` in `io.md`). From M1a it is the later of that clock and the newest cosignature time that the node has accepted.

- A document is valid from its `valid-after` up to, and not including, its `valid-until`. There is no grace period at either end. An expired consensus has one use left: a client may reach a guard of its sample with it to fetch the next one (section BEGIN_DIR).
- A node never sends its clock because of a directory document. A client whose clock is outside the window refuses the consensus and reports `NotYetValid` or `Expired`; it does not adjust the clock.
- Tickets and registrations expire by the rules of `hub.md` and `io.md`, section Timers.

## Static consensus

| Line | Count | Fields |
|---|---|---|
| `caligo-consensus 1` | 1 | |
| `network` | 1 | `public` or `test` |
| `valid-after` | 1 | time, a multiple of 3,600 |
| `fresh-until` | 1 | time, later than `valid-after` |
| `valid-until` | 1 | time, not before `fresh-until` |
| `srv` | 1 | the shared random value, 32 bytes |
| `param` | 0 to 64 | name (`a` to `z`, `0` to `9` and `-`, at most 32 characters), value (u32); sorted by name |
| `profiles` | 1 | names from `path.md`, comma-separated, sorted; always contains `standard` |
| `studio-records` | 1 | count, 0 to 16 |
| (a studio record) | as counted | the whole document of section Studio record, line for line; sorted by studio id, then game id |
| `relays` | 1 | count, 1 to 20,000 |
| `relay` | as counted | section Consensus entry; sorted by fingerprint |
| `signatures` | 1 | count, 1 to 16 |
| `signature` | as counted | key id, then a 10-line block; section Signatures |

The *body* of a consensus is all its bytes up to the `signatures` line, that line not included. The *consensus id* is the SHA-256 of the body. It does not depend on which authorities have signed, so every holder of the same consensus computes the same id.

**Validity.** On the public network `valid-until` is at most 3 hours after `valid-after`, and `fresh-until` is 1 hour after it. The static consensus may last longer; section Test network root gives its limit.

**Parameters.** Day 1 defines the names below. The file in the last column says what a value means and which range it accepts. A missing parameter has the default, and a value outside the range is replaced by the nearest end of the range.

| Name | Default | Meaning in |
|---|---|---|
| `transport-profile` | 1 | `link.md` |
| `relay-link-streams` | 8,192 | `link.md` |
| `relay-link-window` | 67,108,864 | `link.md` |
| `hub-ingress-max` | 1,024 | `hub.md` |
| `hub-egress-max` | 16,384 | `hub.md` |

**The shared random value** is 32 random bytes. It feeds the meeting-relay draw. On day 1 `xtask consensus sign` draws it from the operating system.

**Reading a consensus.** A reader does these steps in this order and stops at the first failure:

1. Check the size, then the first two lines. The `network` value must be the one of the reader's network root.
2. Find the `signatures` line, which is the first line with that keyword; no other document that a consensus can contain has it.
3. Check the signatures as section Signatures says.
4. Check that now is inside the validity window.
5. Parse the body by its table.
6. Fetch the microdescriptor set from the same server and check it (section Microdescriptor). The consensus is usable only after that: guards, middles and exits cannot be chosen without the capabilities, families and onion keys in the set.

A consensus and its set are one unit, the *pair*. A node that cannot get the set drops the consensus that came with it.

No function returns a parsed consensus that has not passed steps 1 to 5. `StoredDirectory` is the one type that may hold an expired pair. Its `verify` does every check of steps 1 to 6 but step 4, on a pair that the client has kept, and it gives out only what a directory circuit to a guard needs. A node that already has a valid consensus replaces it only with one that has a later `valid-after`. A node that checks registrations or tickets also keeps the `valid-after` and the shared random value of the last 3 consensuses it verified, as `hub.md` asks.

```rust
pub enum Network { Public, Test }

impl NetworkRoot {
    pub fn parse(bytes: &[u8], expected: Network) -> Result<NetworkRoot, DirError>;
    pub fn network(&self) -> Network;
}

impl Consensus {
    pub fn verify(bytes: &[u8], root: &NetworkRoot, now: u64) -> Result<Consensus, DirError>;
    pub fn id(&self) -> [u8; 32];
}

impl MicrodescSet {
    pub fn verify(bytes: &[u8], consensus: &Consensus) -> Result<MicrodescSet, DirError>;
}

impl StoredDirectory {
    pub fn verify(consensus: &[u8], microdescs: &[u8], root: &NetworkRoot) -> Result<StoredDirectory, DirError>;
    pub fn valid_until(&self) -> u64;
    pub fn dir_cache(&self, relay: RelayId) -> Option<DirCacheEntry>;
    pub fn same_family(&self, a: RelayId, b: RelayId) -> bool;
}

pub struct DirCacheEntry {
    pub ipv4: Address,
    pub ipv6: Option<Address>,
    pub onion_key: [u8; 32],
}

impl StudioRecord {
    pub fn verify(bytes: &[u8], network: Network) -> Result<StudioRecord, DirError>;
}

pub enum DirError {
    TooLarge,
    Syntax { line: u32 },
    Version,
    WrongNetwork,
    BadSignature,
    TooFewSignatures,
    NotYetValid,
    Expired,
    Digest,
    Incomplete,
    NotAllowedHere,
}
```

`dir_cache` gives nothing for a relay that lacks one of the flags Running, Valid and Guard or the capability `dircache`. `RelayId` and `Address` are the redacting types of `wire.md`.

**Size.** An entry has 137 bytes with an IPv4 address and about 157 with an IPv6 address as well. 1,000 relays take 140 to 160 KB, and each signature takes about 4.6 KB. A consensus of 1,000 relays with both addresses and 3 signatures, and without studio records, must stay under 200,000 bytes (test `consensus_size_1000`).

## Test network root

The network root names the keys that may sign a consensus. A node gets it from its release or its configuration, never from the network.

| Line | Count | Fields |
|---|---|---|
| `caligo-network-root 1` | 1 | |
| `network` | 1 | `public` or `test` |
| `version` | 1 | number, starting at 1 |
| `need` | 1 | how many authorities must sign |
| `authorities` | 1 | count, 1 to 16 |
| `authority` | as counted | key id, then `dependent` or `independent`, then a 6-line block with the composite public key; sorted by key id |

- The key id is the identity fingerprint function of `link.md` over the public key. The reader recomputes it and refuses a mismatch.
- `need` must be more than half of `authorities`.
- `independent` marks an authority that the owner of the project does not run. On the test network all are `dependent`.
- The document has no signature. Whoever controls a node's configuration controls its root. The signed chain of root versions, with the cosigner, log and rebuilder keys, comes in M1a as document version 2.

**The test network root** has `network test`, 3 authorities and `need 2`.

**Which network a node is on** is fixed when it starts: `Network::Public` unless its configuration says otherwise. `NetworkRoot::parse` refuses a root of the other network with `WrongNetwork`. Every document names its network, and every signature covers that line, so a document of one network is never accepted on the other. No public root exists on day 1. A client that is not told to use the test network therefore stops with an error; it never falls back to the test root.

**A production client** is one on `Network::Public`. It refuses the test root, every document of the test network, and each exception in the table below (test `test_root_refused_by_production`). A production build of the SDK cannot be switched to the test network at all; `docs/sdk/c-abi.md` says how.

**What holds under the test network root only.** This is the complete list. Nothing else in `docs/spec/` is relaxed for the test network.

| Exception | On the public network |
|---|---|
| The consensus is static. `valid-until` may be up to 30 days after `valid-after`, and `fresh-until` may be any time between them | `fresh-until` +1 h, `valid-until` +3 h |
| The authorities' keys in the root sign the consensus directly | The root's keys are offline identity keys that certify 90-day signing keys (M1a) |
| Studio records stand in the consensus itself | The consensus carries the digest of the issuer directory (M1a) |
| A studio record is current when its period is the period of the consensus's `valid-after`, for as long as that consensus is valid | Its period must contain now |
| The shared random value is drawn by the signing tool | Commit and reveal among the authorities (M1a) |
| Flags, region classes and weights are what the topology file says, and a relay of an unverified class keeps its Meet flag | Authorities assign them; an unverified class means no Meet flag |
| The relay, AS, family and source-class caps are off in a pool that is below the production minimums (`path.md`, section Pool size) | Such a pool is refused |
| Onion keys do not rotate while the consensus is valid | They rotate as `handshake.md` says |
| The consensus is in no transparency log | An inclusion proof and 2 of 3 cosignatures are required (M1a) |
| Family ids are hashes of the family names in the topology file, without any proof | A family id is the public key of a family key, and the descriptor proves membership (M1a) |
| A family may occur twice in a client's E set (`path.md`, section E set, M1a) | All members of the E set have different families |
| One narrowing for a client's choice of game guards (`path.md`, section Game guard E) | The full rule |

These still hold under the test root: the family rule, the /16 and /32 rules, different ASes for guard and exit, CLASH, 2 of 3 signatures, the validity window, and every check of this file that the table does not name.

**Extra checks on the public network.** `MicrodescSet::verify` refuses with `NotAllowedHere` a consensus on `Network::Public` in which any of these is true:

- a relay has the Meet flag and an unverified region class;
- `capped_weights` of `path.md`, section Pool size, gives for one of these pools the result that the table refuses.

| Pool | Weights as they are | A weight lowered | `Minimums`, `Empty` or `Caps` |
|---|---|---|---|
| all Guard relays; all Fast relays | accepted | refused | refused |
| all Exit relays; the Meet relays of one region class, for each class | accepted | refused | accepted |

"As they are" means that every returned weight is 65,536 times the weight in the entry. Authorities clip weights before they sign, so an honest document has no weight left to lower. `Caps` counts like `Minimums`: no weights can bring such a pool under the caps, so the authorities cannot repair it, and ten Exit relays in four families must not stop the whole network. An Exit or Meet pool with one of the three refusals is refused when something needs it.

**What the signing tool makes.** `scripts/xc xtask consensus sign --topology <file> --out <dir>` writes:

| File | Content | Goes to |
|---|---|---|
| `network-root` | this section | every node |
| `fallback-list` | section BEGIN_DIR | clients, and relays that are not guards |
| `consensus` | section Static consensus | authorities |
| `microdescs` | section Microdescriptor | authorities |
| `authority-list` | section DIR_FETCH | guards |
| `keys/` | the 3 authority keys, and for each node its own identity, signing and onion keys; the studio's identity key, ticket key and hub key | each node gets its own keys; the 3 authority keys and the studio identity key stay with the tool |

The consensus is valid for 14 days from the last full hour, unless `--days` gives another number up to 30, and `fresh-until` is 1 day before `valid-until`.

The tool makes new keys on every run. `keys/` has mode 0700 and its files 0600, and none of it is ever committed. The key files have a private format of `caligo-netdoc`.

The tool takes from the topology, for each relay: a name, its addresses, its flags, its weight, its family name, its region class, its AS number, its source class, its role ceiling and its exit policy. It refuses a topology in which one of them is missing, in which two relays share a family, an IPv4 /16 or an IPv6 /32, in which an entry breaks a rule of section Consensus entry, or in which `capped_weights` of `path.md` gives `Caps` for the pool of all Guard, Fast or Exit relays or for the Meet or the game guard pool of one region class. The keys of the TOML file are in `docs/testnet.md`.

`scripts/xc xtask consensus verify --in <file> --need <n>` reads the `network-root` beside the file, does the steps of section Static consensus for a test-network node, and also fails when fewer than `n` signatures are valid.

## Consensus entry

```text
relay <fingerprint> <ipv4> <ipv6> <flags> <weight> <class> <as> <source> <ceiling> <rtt> <digest>
```

| Field | Form | Meaning |
|---|---|---|
| fingerprint | 32 bytes | the relay's identity fingerprint |
| ipv4 | address and port | required |
| ipv6 | address and port, or `-` | |
| flags | letters from the table below in ASCII order, or `-` | |
| weight | u32 | consensus weight, in units of 1,000 bytes per second |
| class | number and `v` or `u`, such as `1v` | region class of `path.md`, 1 to 12, verified or unverified |
| as | u32, not 0 | the number of the autonomous system of the IPv4 address |
| source | `s`, `p` or `c` | self-hosted, partner or cloud-sold |
| ceiling | `m`, `n` or `x` | role ceiling: middle only; every role but exit; every role |
| rtt | milliseconds, u16, rounded up, or `-` | lowest RTT from the nearest measurer; `-` until measurers exist |
| digest | 32 bytes | digest of the relay's microdescriptor |

Example, with a documentation address and shortened values:

```text
relay JB0y...IvBc 203.0.113.7:443 - FGRSV 12500 1u 64500 s x - fmKg...hGGY
```

The architecture's list of entry fields has no AS number. The AS cap and the rule for guard and exit need one, and a client has no other trusted source for it, so the authorities state it here.

**Flags.** The rules by which authorities assign them are in the architecture and come with voting in M1a.

| Letter | Flag | What a reader may do with the relay |
|---|---|---|
| `B` | BadExit | never use it as an exit |
| `F` | Fast | middle |
| `G` | Guard | guard, game guard, DirCache |
| `H` | HSDir | nothing on day 1 |
| `M` | Meet | meeting relay, game guard |
| `R` | Running | |
| `S` | Stable | |
| `T` | HighTrust | nothing on day 1 |
| `V` | Valid | |
| `X` | Exit | exit |

A relay without both `R` and `V` is not used for anything. There is no flag for service hubs: a studio record names its hub, and the hub's microdescriptor must have the capability.

A reader refuses the whole consensus when an entry has ceiling `m` with any of `G`, `H`, `M` and `X`, or ceiling `n` with `X`.

## Microdescriptor

| Line | Count | Fields |
|---|---|---|
| `caligo-microdesc 1` | 1 | |
| `onion-key` | 1 | X25519 public key, 32 bytes |
| `family` | 0 to 8 | family id, 32 bytes; sorted |
| `exit` | 1 | `reject`, or `accept` and a comma-separated ascending list of 1 to 32 ports |
| `proto` | 1 | the entries `circuit=1`, `dir=1`, `hub=1`, `link=1`, in this order; a value may be a comma-separated ascending list of versions |
| `caps` | 1 | comma-separated names from the table below, sorted, or `-` |

It takes about 185 bytes. An entry's digest is the digest of this document, so the authorities' signatures cover it.

**Capabilities.** They state what the relay offers, so that a client never has to find out by a failed attempt. The relay states them in its signed descriptor; on day 1 the signing tool derives them from the flags and the topology.

| Name | The relay |
|---|---|
| `dircache` | answers BEGIN_DIR |
| `exit` | answers BEGIN and RESOLVE |
| `meet` | accepts HUB messages |
| `svc-hub` | accepts SVC messages |

A flag counts only together with its capability: `G` as DirCache needs `dircache`, `M` as meeting relay needs `meet`, `X` needs `exit` and an `accept` policy. A client treats a flag without it as absent.

**Family ids.** On the public network a family id is the public key of a family key (Tor proposal 321), and the relay's descriptor proves membership (M1a). On the test network it is SHA-256("caligo-test-family-v1" ‖ LP(family name)), with LP as in `handshake.md`. How ids make a family is in `path.md`, section Constraints.

**The microdescriptor set.** Microdescriptors travel only as a set, one for every relay of a consensus:

| Line | Count | Fields |
|---|---|---|
| `caligo-microdescs 1` | 1 | |
| `consensus` | 1 | consensus id |
| `microdescs` | 1 | count, equal to the number of relays |
| (a microdescriptor) | as counted | in the order of the consensus entries |

The reader checks every document against the digest of its entry. If one is missing or does not match, it refuses the whole set with `Incomplete` or `Digest` and tries another DirCache. A DirCache that could leave out some relays could steer paths. For the same reason, and because a request would tell which relay a client is about to use, nobody can ask for a single microdescriptor.

## Studio record

A studio record gives relays, players and `caligo-admit` the same keys for one game in one period. Day 1 has the subset below.

| Line | Count | Fields |
|---|---|---|
| `caligo-studio-record 1` | 1 | |
| `network` | 1 | `public` or `test` |
| `identity-key` | 1 | no field; then a 6-line block with the studio's composite identity key |
| `game` | 1 | game id, 16 bytes |
| `period` | 1 | u32 |
| `ticket-key` | 1 | Ed25519 public key, 32 bytes, that signs registrations, tickets and host changes (`hub.md`) |
| `hub` | 1 | hub relay fingerprint, hub cookie, service static X25519 key, attach key (Ed25519 public key); 32 bytes each. `hub.md` says what they do |
| `signature` | 1 | no field; then a 10-line block |

- **Studio id:** 32 bytes, the identity fingerprint function of `link.md` over the studio's identity key. The record does not state it; the reader computes it.
- **Pinning.** A game build pins the studio id, and an SDK uses a record only if the ids match. A relay has nothing to pin: it takes the records of its consensus, which the authorities have signed.
- **Period:** floor(Unix time / 2,592,000), that is 30-day periods from the Unix epoch.
- **One record per (studio, game, period).** A consensus with two is refused.
- **Digest:** over the whole document, signature included. Registrations and tickets bind it (`hub.md`).
- **The hub relay** must be in the same consensus, with the capability `svc-hub`. If it is not, the SDK cannot reach admission and says so; it uses no other relay.

**Later fields.** They come with document version 2 in M1a: the VOPRF issuer key, the draw key, up to 3 hubs, excluded families and the admission operator (each with the signature of the excluded family's key), the issuance mode, the pseudonym lifetime, the Caligo-clean declaration, and the optional provisioning key, backend key and hosting field. A version 1 record that has any other line than those above is refused, so on day 1 no record can exclude a family from the meeting-relay draw.

## Signatures

All signatures in this file are composite ML-DSA-65 and Ed25519 signatures as `link.md` defines them. Both halves must verify. The signed message is a label followed by LP(body), where LP is the length prefix of `handshake.md`.

| Document | Label | Body | Signed by |
|---|---|---|---|
| Consensus | `caligo-consensus-v1` | all bytes before the `signatures` line | an authority key of the network root |
| Studio record | `caligo-studio-record-v1` | all bytes before the `signature` line | the studio's identity key |
| Relay descriptor (M1a) | `caligo-descriptor-v1` | all bytes before the `signature` line | the relay's signing key |

**The signature block of a consensus.** `signatures <count>`, then for each signature a line `signature <key id>` and a block of 10 lines with the 3,373 bytes. The entries are sorted by key id.

A reader accepts the consensus when all of this is true:

1. every key id is an authority of the reader's network root, and none occurs twice;
2. every signature that is present verifies;
3. there are at least `need` of them.

One bad or unknown signature refuses the document, even when enough good ones remain. An honest server never sends one, and with this rule all readers agree about a document. The test `consensus_2_of_3` covers 3 good signatures, 2 good ones, 1 good one (refused), 2 good and 1 bad (refused), and the same authority twice (refused).

The signer verifies every signature before it writes it. A studio record inside a consensus is verified as well: the authorities' signatures do not replace the studio's.

## BEGIN_DIR

BEGIN_DIR opens a directory stream to a DirCache through a circuit. Every Guard relay is a DirCache. **Clients never contact an authority**: no configuration of a client holds an authority's address.

**Messages.**

1. The client sends BEGIN_DIR with an empty body and a new stream id. It may send DIR_FETCH on that stream at once, without waiting.
2. The relay answers CONNECTED (empty body), or END with reason NOT_DIRECTORY when it is no DirCache. It then ignores the rest of the stream.
3. The client sends one DIR_FETCH.
4. The relay sends the reply of section DIR_FETCH as DATA, cut into pieces of up to 487 bytes without regard to its content, and then END with reason DONE.

Neither side sends XOFF or XON on a directory stream; one that arrives closes the circuit (`wire.md`, section Streams). The client takes the bytes in as they come. What it has to hold is bounded by the length in the reply, which it checks against the limit of section Document format first.

One stream carries one fetch. BEGIN_DIR to the first and only hop of a circuit is the normal case. DIR_DESC_UPLOAD, DIR_DESC_ACK and DIR_VOTE close a circuit on which they arrive.

**Limits.** A DirCache serves at most 8 fetches per link in 10 minutes and 2 at the same time. Past that it answers RATE_LIMITED. It keeps no record of who fetched what.

**What a client fetches, and when.** A client fetches the consensus and then its whole microdescriptor set, always both and always complete. What it fetches and when depends only on the documents, never on what the user does.

- **First contact.** A client without usable guard state (below) counts as a client before its first consensus. It drops a pair of documents that it still has and draws 3 entries of its fallback list, uniformly at random and all different, unless the state directory still has 3 from an earlier start (below). It opens a link and a 1-hop circuit to the first and fetches the consensus and then the microdescriptor set, each on its own stream of that circuit. It closes the link, picks its guards (`path.md`) and uses the fallback list no more. The fallback relay becomes the guard only if the draw picks it. The other two entries are contacted only after a failure.
- **When first contact fails.** The client asks its 3 entries in order, in rounds as `path.md`, section Guards, describes them, and with the same results of an attempt. No guard protects this contact, so the number of entries that can learn the user's address has a limit of its own:
  - In a round without an answer the client keeps its 3 entries. An outage of its own network, a firewall that lets the first datagram out and drops the answers, a captive portal and a clock that is off by more than the certificates allow all look like this, and in some of these cases every entry that is asked learns the address.
  - In a round with an answer the network works. The client then replaces each entry that was silent in it by a new draw. It does not replace one that was undecided, for example because it refused the connection, and never one that has proved its identity, in this round or before.
  - So at most 3 entries prove their identity to the client, and after that it only asks these again. An entry whose LINK_AUTH held except for the time (`Clock` in `io.md`) has proved it too. A client with a wrong clock refuses every consensus, and a client whose list is served by nobody who has a valid one finds none; without this limit both would visit the whole list.
  - A file of its own in the state directory holds the fingerprints of the 3 entries, and for each whether it has proved its identity, until a first contact succeeds. The client writes an entry there before it sends it the first datagram. The next start goes on with the same 3, so a restart shows the address to nobody new, whether the entries answered, refused or were silent. An entry that is no longer in the installed fallback list is replaced by a new draw.
  - **The price.** Three entries that are all gone look the same as a dead network, as with guards. The client then keeps asking them until a release brings a list without them, or until the user resets it by deleting this file.
- **Why both from the fallback.** The architecture has the client fetch only the consensus there. That cannot work: the onion key, the families and the capability `dircache` of a guard stand in the set, so without the set there is no guard to fetch it from. The visit stays a single one, the relay learns nothing more from the second fetch, and it cannot leave out or change a microdescriptor, because the signed entries hold their digests.
- **1-hop circuits before a consensus.** The fallback list gives the onion key that the circuit needs.
- **Usable guard state** is a guard sample (`path.md`, section Guards) with at least one usable member and a pair, in the state directory or in memory, that `StoredDirectory` accepts. A client that has it fetches from its guards, whether the pair is still valid or not, and however long ago it expired. After a night in suspend a laptop therefore contacts its own guard and no fallback relay.
- **Refresh.** With W = `valid-until` − `fresh-until`, a client fetches at a uniformly random time in the interval from `fresh-until` + W/8 to `valid-until` − W/8, over a 1-hop circuit to its guard. If that time has passed when the client starts or wakes up, it fetches at once. It also fetches at once when its pair expires while it runs. That ends a wait after a failure (below), and the waits after it go on from the length they had reached. DirCaches fetch in the first W/8.
- **With an expired pair** a client builds no new circuit but this one: a 1-hop circuit to a guard of its sample, for BEGIN_DIR, with the address and onion key from `StoredDirectory`. It draws no relay, changes nothing in its sample and opens no stream but directory streams. Circuits that exist go on. Everything else waits for the new pair.
- **Back to the fallback list.** A client with usable guard state goes back to the list in one case only. All of this must be true: its pair has expired; it has asked every guard in use and none has served; at least one of them closed the CREATE with HANDSHAKE_FAILED after it had proved its identity, which means that its onion key has rotated (`handshake.md`, section Onion key rotation); and if any of the others refused or was undecided, the failing time of `path.md`, section Guards, rule 5, has reached 10 minutes, with at least 3 rounds in it. That time starts at the first round that failed, so it is never over at the first try after an idle hour or a night in suspend. If a further member of the sample is due in the same round, the client does not ask it but goes back to the list. The client then drops the pair, counts from then on as a client before its first consensus, keeps its guard sample, and goes on as at first contact.

  The age of the pair alone is no reason, because it rests on the client's own clock. Nor are guards that merely do not answer or refuse, however long that lasts: the client goes on by the rules of `path.md`, section Guards. Otherwise every outage would show the client's address to one more fallback relay.
- **Failure.** A fetch has failed when the relay did not serve the circuit (`path.md`, section Guards), and after an error, a refused document or 30 seconds without a byte. A refresh has also failed when the client has a valid consensus and the one that arrives has no later `valid-after`: the server lags behind or withholds the new one, and the client does not ask it for the set. After a failure the client drops what this fetch brought, keeps the pair it has, and asks for both documents again at the next guard in use, or at first contact at the next of its 3 entries.
- **Waiting.** When a round has brought no new pair, the client waits and begins again with the first, until it has one. After a round in which no relay served the circuit, the wait is the one of `path.md`, section Guards, rule 3 or 4, and no other: 1 minute that does not grow if nobody answered, so the client is back soon after its network is, and at most 5 minutes otherwise. After a round in which a relay served the circuit but no new pair came, it is 10 seconds, doubling up to 10 minutes, each wait multiplied by a random factor from 0.5 to 1.5.
- **Who is asked in a refresh** is a matter of `path.md`, section Guards. Guards that serve the circuit but have no newer consensus have not failed, so they never lead the client to further members of its sample. Otherwise an outage of the authorities would show every client's address to its whole sample.
- **State.** A client with a state directory keeps its newest pair there, also after it has expired. It verifies both documents again when it loads them. A pair that fails any check but the time is deleted. A pair that is not valid yet, because the clock was set back, is treated like an expired one. A client that starts without a state directory (tests only) makes a first contact at every start.

No other source of relays exists: no DNS name, no website and no address that a peer or a studio supplies.

**The fallback list.** It ships with the release or, on the test network, stands beside the network root.

| Line | Count | Fields |
|---|---|---|
| `caligo-fallback-list 1` | 1 | |
| `network` | 1 | `public` or `test` |
| `fallbacks` | 1 | count, 3 to 200 |
| `fallback` | as counted | fingerprint, IPv4 address and port, IPv6 address and port or `-`, onion key (32 bytes); sorted by fingerprint |

The list is as trustworthy as the configuration it comes with. A bad entry can refuse service or learn that an address uses Caligo; it cannot make a client accept a false consensus. The onion keys in it go stale when relays rotate them. A relay's identity is still proved by LINK_AUTH, so on the public network a release that is older than the rotation needs another way to a 1-hop circuit; that is open and decided before M3.

**Relays.** A guard fetches from the authorities (section DIR_FETCH). Every other relay, among them the Meet relays and the service hub, fetches as a client does: over BEGIN_DIR, both documents from a random entry of its fallback list at start, and from a random DirCache of its consensus after that. The rules for refresh, failure and waiting in this section hold for it too: after a failure it asks another random DirCache, or another random entry of its list. Once its pair has expired it drops it, counts as before its first consensus and asks the fallback list as at start. The limit of 3 entries protects a user's address and does not hold for relays.

## DIR_FETCH

DIR_FETCH asks for one document. Its body has 33 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | kind |
| 1 | 32 | selector |

| Kind | Document | Selector |
|---|---|---|
| 1 | the consensus | 32 zero bytes |
| 2 | the microdescriptor set | the consensus id |
| 3 to 6 | kept for the network-root chain, the issuer directory, a studio record and log proofs (M1a) | |

The selector of kind 2 exists because a DirCache can already have the next consensus. A DirCache keeps the set of its current and of its previous consensus until the previous one expires.

**The reply** is a header and the document:

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | status |
| 1 | 4 | length of the document, u32 big-endian |
| 5 | length | the document, only with status OK; otherwise the length is 0 |

| Status | Name | Meaning |
|---|---|---|
| 0 | OK | |
| 1 | NOT_FOUND | no document of this kind with this selector |
| 2 | NOT_READY | this server has no valid consensus yet |
| 3 | REFUSED | the requester may not fetch here |
| 4 | RATE_LIMITED | |
| 5 | BAD_REQUEST | unknown kind, or a selector that must be zero and is not |
| 6 | STATIC | only in DIR_DESC_ACK |

The requester refuses a length above the limit of section Document format, and allocates as bytes arrive and not by the length field. Too few or too many bytes make the reply invalid. The reply proves nothing by itself: the requester verifies the document as if it had come from an enemy.

**DirCaches serve verified documents only.** A DirCache verifies a document completely before it serves it, serves the exact bytes it verified, and stops at `valid-until` with NOT_READY (test `dircache_serves_verified_only`).

**On a link to an authority** there are no cells and no circuits. After LINK_AUTH in both directions, every bidirectional stream except the link stream is one directory exchange. The relay opens it, sends one message and finishes its side. The authority sends one answer and finishes its side. Each message has this header:

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | command, the number of the relay message with this name in `wire.md` |
| 1 | 1 | flags, 0 |
| 2 | 4 | length of the body, u32 big-endian |

The body of a DIR_FETCH is the same 33 bytes. Its answer is the reply above, without this header.

**Who may fetch.** An authority looks up the fingerprint that the peer proved in the consensus it serves. A peer with the Guard flag may fetch. Every other relay of that consensus gets REFUSED. A link whose peer is not listed there, or presents no identity, is closed with code 5 (IDENTITY). An authority accepts no CREATE. It serves at most 8 fetches per guard in 10 minutes.

**The authority list** tells a guard where the authorities are: `caligo-authority-list 1`, `network`, `authorities <count>` (1 to 16), then for each `authority <fingerprint> <ipv4> <ipv6 or ->`, sorted by fingerprint. The fingerprint is that of the authority's *link* identity, which is a different key from the one that signs the consensus. The key that signs a consensus is never on a machine that serves it.

A guard asks one authority, chosen at random, and goes on to the next after a failure. What a failure is, what the guard keeps after one, the waiting times and the fetch at once when its pair expires are the rules for clients in section BEGIN_DIR. So an authority that still serves the consensus the guard already has counts as failed for this refresh, and the guard asks the next one (test `dircache_old_consensus_next_authority`, built by P3-T3).

## DIR_DESC_UPLOAD

A relay tells the authorities about itself with a descriptor. **Day 1 has no use for it**: relays send none, and an authority answers any upload with STATIC. The form is fixed here so that M1a only has to add the voting.

**The exchange.** On a link to an authority, a relay opens a stream and sends DIR_DESC_UPLOAD with the descriptor as its body. The authority answers DIR_DESC_ACK. Both have the 6-byte header of section DIR_FETCH.

| Offset | Size | Field of the DIR_DESC_ACK body |
|---|---|---|
| 0 | 1 | status, from the table of section DIR_FETCH |
| 1 | 32 | digest of the descriptor as received |

An authority takes one upload per relay in 10 minutes and answers RATE_LIMITED past that. It refuses a body above 32 KiB by its length field, before it reads it. It accepts a descriptor only from the relay it describes: the identity key in it must be the one that LINK_AUTH proved. A relay uploads to every authority, when something in its descriptor changes and every 18 hours.

**The descriptor.**

| Line | Count | Fields |
|---|---|---|
| `caligo-descriptor 1` | 1 | |
| `network` | 1 | `public` or `test` |
| `identity-key` | 1 | then a 6-line block |
| `certificate` | 1 | then a 15-line block: the signing-key certificate of `link.md`, 5,373 bytes |
| `published` | 1 | time |
| `address` | 1 | IPv4 address and port, IPv6 address and port or `-` |
| `class` | 1 | the region class the relay claims |
| `source` | 1 | as in the consensus entry |
| `ceiling` | 1 | as in the consensus entry |
| `capacity` | 1 | u32, in units of 1,000 bytes per second |
| `onion-key`, `family`, `exit`, `proto`, `caps` | as in the microdescriptor | as in the microdescriptor |
| `signature` | 1 | then a 10-line block, by the signing key in the certificate |

M1a adds the family proofs and the statement of who pays for, administers, hosts and holds the keys of the relay, as version 2. Until then an authority must not take a `family` line of a descriptor as proof of anything.

**DIR_VOTE** is kept for the exchange of votes between authorities (M1a). A day-1 authority closes a stream that starts with it.

## Tests

P3-T1 builds the documents and at least the tests that PLAN.md names. Beyond them, these cases must be covered:

- every rule of section Document format has a document that breaks only that rule and is refused;
- a line of 512 bytes is accepted and one of 513 is refused (`line_bound_512`);
- a studio record survives parsing and writing byte for byte (`studio_record_roundtrip`);
- each row of the exception table of section Test network root that a document can show is refused on `Network::Public` (`test_root_refused_by_production`);
- a set with one microdescriptor left out, exchanged or changed is refused;
- an expired pair is refused by `Consensus::verify` and accepted by `StoredDirectory::verify`, which refuses every other defect and gives no entry for a relay that is no guard or no DirCache (`stored_directory_guards_only`);
- random bytes never cause a panic or an allocation above the limits.
