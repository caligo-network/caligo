# Caligo wire format

This file fixes the bytes that Caligo relays, clients and services exchange inside a QUIC link: cells, relay messages, circuit creation, link messages, and the TLV encoding of configuration blobs. It also fixes three rules that every decoder shares: which addresses an exit or a client refuses, how identifiers are kept out of logs, and what happens to input that does not match.

The aim is that someone who has read only this file can write a compatible decoder. What the bytes mean is defined elsewhere, and each fact has one home:

| Subject | Home |
|---|---|
| Every offset, size, number and limit below | this file |
| TLS, the QUIC transport profile, the link stream, signatures and checks of LINK_AUTH, the identity fingerprint | `docs/spec/link.md` |
| The values inside CREATE and CREATED, key derivation, the per-hop encryption (CGO) | `docs/spec/handshake.md` |
| Bodies of the HUB and SVC messages | `docs/spec/hub.md` |
| End-to-end sessions, frames and channels | `docs/spec/game.md` |
| Directory messages and documents | `docs/spec/dir.md` |
| Which relays a circuit uses | `docs/spec/path.md` |
| The SDK's configuration blobs | `docs/sdk/c-abi.md` |
| The SOCKS front end | `docs/spec/socks.md` |

## Conventions

- **Must, may.** "Must" is a requirement. "May" is a permission that the other side has to cope with.
- **Integers** are unsigned and big-endian: `u8`, `u16`, `u32`, `u64`. This holds for every format in this file, the TLV blobs included.
- **Offsets** count from 0. "Bytes 6 to 15" includes both ends.
- **Sizes** are in bytes. 1 KiB is 1,024 bytes and 1 MiB is 1,048,576 bytes.
- **Hexadecimal** examples show bytes in the order they are sent.
- **Times** are `u64` seconds since 1970-01-01 00:00:00 UTC, without leap seconds. "No client clock" lists the only fields that hold one.
- **Random** means drawn from the operating system's random generator or from a generator seeded by it.
- **Initiator** is the end that opened a circuit. **Relay end** is the circuit's last hop, the relay at which the circuit currently stops. A relay that passes cells on without being the last hop is a **forwarder**.
- **Refusals** have three sizes. "Close the circuit" means the action in "Circuit close codes", with code PROTOCOL unless another is named. "Close the link" means closing the QUIC connection with a code from the same table, PROTOCOL unless another is named (`link.md` says which codes a link uses). "Refuse the blob" means returning an error and using none of its content.

**Address and port.** Wherever a layout has an address-and-port field, it is 18 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 16 | IPv6 address in network order; an IPv4 address `a.b.c.d` is written as the mapped address `::ffff:a.b.c.d` |
| 16 | 2 | port, 1 to 65,535 |

Two messages have this field: EXTEND and NETINFO. In it a decoder refuses port 0, the mapped form of `0.0.0.0`, and every address in `::/96`. That block holds `::`, `::1` and the old form `::a.b.c.d` of an IPv4 address, which has only the mapped form here. The all-zero field in the NETINFO of a client is the one exception. Because `::1` is refused, a link over loopback uses `127.0.0.1`.

These refusals hold for the 18-byte field and nowhere else. BEGIN and RESOLVED carry addresses without a port, and section Streams says there which of them are malformed.

**Composite keys and signatures.** A composite public key is 1,984 bytes: the ML-DSA-65 key (1,952), then the Ed25519 key (32). A composite signature is 3,373 bytes: the ML-DSA-65 signature (3,309), then the Ed25519 signature (64). This is the serialisation of `id-MLDSA65-Ed25519-SHA512` in RFC 10073.

## Cell

After a circuit has been created, both directions of its QUIC stream carry nothing but cells. A cell is always 509 bytes.

| Offset | Size | Field |
|---|---|---|
| 0 | 16 | tag |
| 16 | 493 | body |

- The whole cell is encrypted once per hop, as `handshake.md` section CGO says. A forwarder sees 509 bytes it cannot read and passes them on.
- There is no circuit number, command or length outside the encryption. The QUIC stream names the circuit.
- Cell number k (from 0) of a direction is at stream offset 1,527 + 509 × k, because a 1,527-byte unit comes first (sections CREATE and CREATED).
- QUIC may cut the stream anywhere. A receiver collects 509 bytes before it does anything with a cell and never acts on part of one.
- A cell belongs to one circuit. It is never split across circuits, and one stream never carries two circuits.
- When an endpoint has removed its layer, either the tag shows that the cell is meant for it (it is "recognised") or not. A forwarder sends an unrecognised cell on, and closes the circuit if it recognises one, because every message is between the initiator and the relay end. The relay end, which has nobody to send it to, closes the circuit. An initiator that recognises a cell from no hop closes the circuit.
- An initiator accepts cells from the relay end only. A cell recognised as coming from an earlier hop closes the circuit.

## Relay message header

The body of a recognised cell starts with a 6-byte header:

| Offset in the body | Offset in the cell | Size | Field | Allowed values |
|---|---|---|---|---|
| 0 | 16 | 1 | command | the table in "Relay commands" |
| 1 | 17 | 1 | flags | bit 0 (`0x01`) is MORE; bits 1 to 7 are 0 |
| 2 | 18 | 2 | id | by the command's id class |
| 4 | 20 | 2 | length | 0 to 487 |
| 6 | 22 | length | data | |
| 6 + length | 22 + length | 487 − length | padding | anything |

- **One message or fragment per cell.** Nothing after the data is parsed, so a cell never holds two messages. In this Caligo differs from Tor proposal 340, which also packs messages together.
- **Padding.** The sender fills it with random bytes. The receiver ignores it: it does not check it and does not report it. Section SENDME says why it must not be predictable.
- **MORE** means that the message continues in the next cell (section Fragmentation).
- **id** is a stream id, a slot, or 0.

A decoder checks a header in this order and closes the circuit at the first failure:

1. length is at most 487;
2. the command is in the table, is allowed in this direction, and is allowed on this circuit;
3. flags bits 1 to 7 are 0;
4. the id fits the command's id class;
5. the fragment rules hold;
6. the message is no larger than the command's maximum.

Only then does it read the data. A header with length 13, command DATA and stream 1, followed by its data, looks like this: `12 00 0001 000d`.

## Relay commands

**Id classes.** Z: the id is 0. S: the id is a stream id, never 0. C: the id is a slot, any value, and `hub.md` gives its meaning.

**Sender.** I is the initiator, R the relay end, B either.

**Body size** is the size after reassembly. Its upper end is the command's **maximum**, which the fragment rules use. A command whose maximum is 487 or less is never fragmented, so MORE on it closes the circuit. Where the table says "at most", the file named under "Layout" gives the exact size or sizes, and any other size closes the circuit. SVC_DATA is the exception: the hub checks only the maximum, and the two end points check the size as `hub.md` says.

**Counted commands** (section SENDME) never have a maximum above 15,097 bytes, which is 31 cells. When every cell has arrived, at most 30 counted cells are still without a SENDME, so at least 94 of the window of 124 are free, and a message of 31 cells can always start sooner or later. A version with a window below 61 cells would need a smaller maximum or another rule for starting a message.

| Value | Command | Id | Sender | Body size | Layout |
|---|---|---|---|---|---|
| `0x01` | EXTEND | Z | I | exactly 1,364 | EXTEND |
| `0x02` | EXTENDED | Z | R | exactly 1,154 | EXTENDED |
| `0x03` | SENDME | Z | B | exactly 16 | SENDME |
| `0x04` | DROP | Z | B | exactly 0 | Padding |
| `0x10` | BEGIN | S | I | 6 to 258 | Streams |
| `0x11` | CONNECTED | S | R | exactly 0 | Streams |
| `0x12` | DATA | S | B | 1 to 487 | Streams |
| `0x13` | END | S | B | exactly 1 | Streams |
| `0x14` | RESOLVE | S | I | 2 to 254 | Streams |
| `0x15` | RESOLVED | S | R | 2 to 322 | Streams |
| `0x16` | XOFF | S | B | exactly 0 | Streams |
| `0x17` | XON | S | B | exactly 0 | Streams |
| `0x20` | BEGIN_DIR | S | I | exactly 0 | `dir.md` |
| `0x21` | DIR_FETCH | S | I | exactly 33 | `dir.md` |
| `0x22` | DIR_DESC_UPLOAD | | | never on a circuit | `dir.md` |
| `0x23` | DIR_DESC_ACK | | | never on a circuit | `dir.md` |
| `0x24` | DIR_VOTE | | | never on a circuit | `dir.md` |
| `0x30` | HUB_ESTABLISH | Z | I | at most 495 | `hub.md` |
| `0x31` | HUB_ESTABLISHED | Z | R | exactly 0 | `hub.md` |
| `0x32` | HUB_ATTACH | Z | I | at most 98 | `hub.md` |
| `0x33` | HUB_ATTACHED | Z | R | at most 2 | `hub.md` |
| `0x34` | HUB_JOIN | Z | I | at most 529 | `hub.md` |
| `0x35` | HUB_JOINED | Z | R | at most 2 | `hub.md` |
| `0x36` | HUB_REFUSED | Z | R | at most 10,790 | `hub.md` |
| `0x37` | HUB_DATA | C | B | 24 to 1,461 | End-to-end packet |
| `0x38` | HUB_HANDSHAKE | C | B | at most 2,320 | `game.md` |
| `0x39` | HUB_LEAVE | C | B | at most 1 | `hub.md` |
| `0x3A` | HUB_HOST_CHANGE | Z | B | at most 158 | `hub.md` |
| `0x3B` | HUB_QUERY | Z | I | at most 104 | `hub.md` |
| `0x3C` | HUB_ELECTED | Z | R | at most 10,789 | `hub.md` |
| `0x3D` | HUB_PING | Z | R | at most 8 | `hub.md` |
| `0x3E` | HUB_PONG | Z | I | at most 8 | `hub.md` |
| `0x3F` | HUB_PEER | C | R | at most 200 | `hub.md` |
| `0x40` | SVC_ATTACH | Z | I | at most 96 | `hub.md` |
| `0x41` | SVC_ATTACHED | Z | R | exactly 0 | `hub.md` |
| `0x42` | SVC_DATA | C | B | at most 14,630 | `hub.md` |
| `0x43` | SVC_CLOSE | C | B | at most 1 | `hub.md` |
| `0x44` | SVC_OPEN | Z | I | at most 32 | `hub.md` |

- **Ranges.** `0x01` to `0x0F` manage circuits, `0x10` to `0x1F` streams, `0x20` to `0x2F` the directory, `0x30` to `0x4F` hubs. `0x00` is never a command, so a body of zeros is refused. Every value that is not in the table is unknown.
- **Unknown commands** close the circuit at the first fragment, before any of the message is stored. They are not skipped: every endpoint of one transport profile knows the same commands, so an unknown one is an error or an attack. A new command needs a new profile version (`link.md`).
- **Numbers are never reused** after a command has been retired.
- **DIR_DESC_UPLOAD, DIR_DESC_ACK and DIR_VOTE** have numbers here so that no other message takes them. They travel only on links to a directory authority, which carry no cells, in the framing that `dir.md` defines. On a circuit they are treated as unknown.
- **Roles.** A relay end that does not have the role a known command needs answers as follows, and keeps the circuit unless stated: BEGIN or RESOLVE at a relay that is not an exit, END with EXIT_POLICY; BEGIN_DIR at a relay that is no directory cache, END with NOT_DIRECTORY; any hub command at a relay without that role, close the circuit with REFUSED.
- **No one-hop exits.** A relay end answers BEGIN and RESOLVE with END, reason EXIT_POLICY, if the previous hop did not authenticate as a relay with LINK_AUTH. BEGIN_DIR and the hub commands are allowed on a one-hop circuit.

## Fragmentation

A message longer than 487 bytes is cut into fragments, one per cell, in the way of Tor proposal 340.

**Sender.**
- Every fragment has the full 6-byte header, with the same command and the same id.
- Every fragment except the last has MORE set and carries exactly 487 bytes.
- The last fragment has MORE clear and carries the remaining 1 to 487 bytes. A message whose size is a multiple of 487 ends with a full fragment, never with an empty one.
- A message of 487 bytes or less is one cell with MORE clear. An empty message is one cell with length 0.
- The fragments of a message follow each other directly in their direction of the circuit. No other message, not even a SENDME, goes between them.
- If the command counts against the window (section SENDME), the sender starts the message only when the window covers all of its cells. Without this rule two ends could each stop in the middle of a message, waiting for a SENDME that the other end may not send.

**Receiver.** It keeps one reassembly buffer per circuit and direction, with the command, the id and the bytes so far. After the header checks:

1. If a message is open and the command or the id differs from it, close the circuit.
2. If MORE is set and the length is not 487, close the circuit.
3. If MORE is set and the command's maximum is 487 or less, close the circuit.
4. If a message is open, MORE is clear and the length is 0, close the circuit.
5. If the bytes so far plus this length exceed the command's maximum, close the circuit. This comes before the bytes are stored.
6. Append the data. If MORE is clear, the message is complete: check its exact or minimum size, decode it, and empty the buffer.

- The buffer grows with the bytes that have arrived, never to a size that a header promises, and never beyond the command's maximum. No maximum is above 16,384 bytes, so a circuit holds at most that much unfinished message per direction. A relay counts the buffer in its memory limit.
- When a circuit closes with a message open, the fragments are dropped unread.
- Forwarders cannot see fragments and take no part.

A message of 1,364 bytes becomes three cells with lengths 487, 487 and 390, the first two with MORE. One of 1,461 bytes fills three cells exactly.

## CREATE

The first message on a new circuit's stream. Whoever opens the circuit's stream on a link sends it: the client to its first hop, or a relay that carries out an EXTEND.

**Payload, 1,314 bytes:**

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 2 | length | 1,312 (`0520`) |
| 2 | 32 | ID, identity fingerprint of the relay addressed | checked as `handshake.md` says |
| 34 | 32 | B, onion key of that relay | checked as `handshake.md` says |
| 66 | 32 | X, the client's ephemeral X25519 key | checked as `handshake.md` says |
| 98 | 32 | MAC | checked as `handshake.md` says |
| 130 | 1,184 | EK, the client's ephemeral ML-KEM-768 encapsulation key | checked as `handshake.md` says |

**Unit on a stream, 1,527 bytes** (3 × 509):

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 1,314 | payload | above |
| 1,314 | 1 | link flags | 0 |
| 1,315 | 212 | padding | all 0 |

- The unit has no type byte. The first 1,527 bytes from the side that opened the stream are always a CREATE unit.
- The unit is not encrypted with a hop key, only by the link.
- **Link flags.** The byte belongs to the link and is not part of the payload, so EXTEND does not carry it. Bit 0 (`0x01`) is kept for the terminal flag of a later milestone. In this version every sender writes 0 and every receiver refuses anything else.

The receiver collects 1,527 bytes and then checks, in this order: the length is 1,312; the link flags are 0; the padding is all zero. A failure closes the circuit with PROTOCOL. A failure of a check in `handshake.md`, section "Relay reply", closes it with the code given there.

- The receiver closes the circuit with TIMEOUT if the unit is not complete 10 seconds after the stream opened.
- The side that sent CREATE sends nothing more until it has CREATED. If more than 1,527 bytes have arrived before the receiver has sent CREATED, it closes the circuit.
- A relay that cannot take the circuit closes it with RESOURCE_LIMIT.

## CREATED

The answer to CREATE: the first 1,527 bytes in the other direction of the same stream.

**Payload, 1,154 bytes:**

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 2 | length | 1,152 (`0480`) |
| 2 | 32 | Y, the relay's ephemeral X25519 key | checked as `handshake.md` says |
| 34 | 32 | AUTH | checked as `handshake.md` says |
| 66 | 1,088 | CT, the ML-KEM-768 ciphertext | checked as `handshake.md` says |

**Unit on a stream, 1,527 bytes:** the payload, then 373 bytes of padding, all 0.

The receiver checks the length and the padding; a failure closes the circuit with PROTOCOL. A client then runs the checks of `handshake.md` and closes with HANDSHAKE_FAILED if one fails. A relay that is carrying out an EXTEND does not look inside the 1,152 bytes: it cannot verify them and passes them back in EXTENDED.

There is no message for a refused CREATE. The relay closes the circuit, and the close code says why.

After CREATED, both directions carry cells (section Cell).

## EXTEND

Asks the relay end to open the circuit's next hop. The body is 1,364 bytes, sent as three cells with lengths 487, 487 and 390:

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 32 | identity fingerprint of the next relay | a relay in the consensus |
| 32 | 18 | address and port of the next relay | one of that relay's own in the consensus |
| 50 | 1,314 | CREATE payload | length field 1,312 |

The CREATE payload is unpadded. The link flags and the padding of the CREATE unit are not in EXTEND: the relay adds them, as zeros, on its own link to the next relay.

The relay end checks, in this order, and closes the circuit with the code given:

1. The body is exactly 1,364 bytes, the address and port (offset 32) are not among those that "Conventions" refuses, and the length field (offset 50) is 1,312, else PROTOCOL. The other 1,312 bytes of the CREATE payload are passed on unchecked: if they name another relay than offset 0 does, the next relay refuses them.
2. It has carried out no EXTEND on this circuit, and has received no stream command, hub command or SENDME on it, else PROTOCOL. A circuit is built first and used afterwards.
3. The fingerprint is not its own, and not that of the previous hop if that hop authenticated as a relay, else PROTOCOL.
4. The fingerprint is listed in a consensus the relay currently accepts (`dir.md`), and the address and port are one of the pairs listed there for it, else REFUSED. A client therefore cannot make a relay send packets to an address of the client's choosing. `special_addr` is not applied here, because the consensus has already named the address.

The relay then uses an open link to that relay or opens one. If it cannot connect, it closes the circuit with CONNECT_FAILED; if the other side proves a different identity, with IDENTITY. It opens a new stream on that link and sends the CREATE unit. If no CREATED unit has come after 10 seconds, it closes the circuit with TIMEOUT.

From the moment it accepts an EXTEND until it has sent EXTENDED, any cell from the initiator closes the circuit. After EXTENDED the relay is a forwarder.

## EXTENDED

The answer to EXTEND. The body is the unpadded CREATED payload, 1,154 bytes, sent as three cells with lengths 487, 487 and 180:

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 1,154 | CREATED payload | length field 1,152 |

- It is the last message this relay originates on the circuit. From then on it only adds its layer to cells that come from the next hop.
- An initiator accepts it only from the hop it sent EXTEND to, and only once per EXTEND. Otherwise, or if the size or the length field is wrong, it closes the circuit.
- The new hop becomes the relay end when the checks of `handshake.md` pass. If they fail, the initiator closes the circuit.
- A failed extension closes the whole circuit. There is no message that cuts a circuit back to a shorter one.

## Circuit close codes

Closing a circuit means resetting the sending side of its QUIC stream (RESET_STREAM) and asking the other end to stop (STOP_SENDING), both with one of these application error codes:

| Code | Name | Meaning |
|---|---|---|
| 0 | NONE | ordinary end, or no reason given |
| 1 | PROTOCOL | bytes that this file or a file it names does not allow |
| 2 | INTERNAL | a fault inside the relay |
| 3 | RESOURCE_LIMIT | out of memory, streams or rate budget |
| 4 | CONNECT_FAILED | the next relay could not be reached |
| 5 | IDENTITY | the next relay proved another identity |
| 6 | HANDSHAKE_FAILED | a CREATE or CREATED was not acceptable |
| 7 | REFUSED | the relay does not take this duty or this next hop |
| 8 | TIMEOUT | something took too long |
| 9 | SHUTDOWN | the relay is stopping |

- A receiver treats any other code as NONE. The code is a hint for statistics and retries. It is not authenticated end to end, so no security decision may rest on it.
- **Forwarding a close.** A relay that sees one of a circuit's two streams end closes the other at once and drops the circuit's queued cells. Towards the initiator it passes a code from the table on unchanged. Away from the initiator it always sends NONE, whatever it received, so later hops do not learn why.
- **An initiator** always sends NONE, whatever the cause. Where this file tells an initiator to close with another code, that is the reason it records for itself.
- **End of stream.** A stream that ends normally (FIN) after a whole unit or a whole cell is a close with NONE. One that ends inside a unit or a cell is a close with PROTOCOL.
- Keys, reassembly buffers and queues of a closed circuit are erased.

## Link messages

Besides circuits, a link carries link messages on the link stream. `link.md`, section LINK_AUTH, says which QUIC stream that is, in which order the messages come and how long each side waits. Every link message starts with a 4-byte header:

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 1 | type | below |
| 1 | 1 | flags | 0 |
| 2 | 2 | length of the body | exactly the size below |

| Type | Message | Body size | With header |
|---|---|---|---|
| 1 | LINK_AUTH | 10,738 (`29f2`) | 10,742 |
| 2 | NETINFO | 26 (`001a`) | 30 |
| 3 | PADDING | 505 (`01f9`) | 509 |
| 4 | FLOW_OPEN | kept for datagram circuits, unknown in this version | |
| 5 | FLOW_CLOSE | kept for datagram circuits, unknown in this version | |

- A receiver checks the 4 header bytes before it waits for a body. An unknown type (0, 4, 5 and everything above), non-zero flags, or a length other than the one in the table closes the link. No body length is ever taken from the sender.
- A side sends LINK_AUTH at most once and NETINFO exactly once per link. A second one closes the link.
- A message that comes at a point where `link.md` does not allow it closes the link.
- Link messages are not cells. They are not encrypted beyond the link and count against no window.

## LINK_AUTH

A relay's proof that it holds the identity it is listed under. Only relays and directory authorities send it, on every link, both as responder and as initiator. A client or service never sends one. The body is 10,738 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 1,984 | identity key, composite public key |
| 1,984 | 8 | certificate valid from, `u64` time |
| 1,992 | 8 | certificate valid until, `u64` time |
| 2,000 | 1,984 | signing key, composite public key |
| 3,984 | 3,373 | certificate signature, composite, by the identity key |
| 7,357 | 8 | timestamp, `u64` time on the relay's clock, inside the certificate's window |
| 7,365 | 3,373 | link signature, composite, by the signing key |

- Bytes 1,984 to 7,356 (5,373 bytes) are the signing-key certificate. Other documents may carry the same 5,373 bytes.
- The message has no version field. The labels inside both signatures carry the version (`link.md`).
- The role byte, the two fingerprints, the exporter value and the TLS key that the link signature covers are not sent, because the verifier knows them or computes them (`link.md`).
- **The timestamp lies in the certificate's window.** After the size, a decoder checks that valid from ≤ timestamp < valid until. Otherwise it closes the link with PROTOCOL, before any signature is checked. The rule compares three fields of the message with each other and uses no clock. If valid from is not below valid until, no timestamp passes. A client that refuses the message sends the close code NONE instead, here as for every failed check of LINK_AUTH (`link.md`, section Checks).
- A decoder refuses no other value in this layout by itself. The comparison of the certificate with the current time, its longest lifetime, the fingerprint, the signatures, the order of these checks and their close codes are in `link.md`.

With valid from 1,000,000 and valid until 3,592,000 (30 days later), a decoder decides:

| Timestamp | Result |
|---|---|
| 1,000,000 | accepted |
| 3,591,999 | accepted |
| 999,999 | PROTOCOL |
| 3,592,000 | PROTOCOL |
| 0 | PROTOCOL |
| 2^64 − 1 | PROTOCOL |

## NETINFO

The body is 26 bytes:

| Offset | Size | Field | From a relay | From a client or service |
|---|---|---|---|---|
| 0 | 8 | timestamp, `u64` time | its clock, not 0 | 0 |
| 8 | 18 | observed address and port | the source address and port it sees the receiver at | all 0 |

- **A client's NETINFO is a constant:** `02 00 001a`, then 26 zero bytes. A client has no field for its clock, its own address, or the address it reached the relay at.
- **A relay enforces this.** A side that has not sent LINK_AUTH is a client or service, and a non-zero byte in its NETINFO closes the link, so no client that leaks one can stay in use unnoticed.
- A side that has sent LINK_AUTH is a relay. A zero timestamp or an invalid address in its NETINFO closes the link.
- There is no field for the sender's own addresses. Relay addresses come from the consensus only.
- A client may compare the timestamp with its own clock to warn the user about a wrong clock. It never sends the difference, and one relay's word never changes how it judges a document's validity.
- The observed address is a hint and may be a lie. It is an identifier (section "Redacting types"), is not stored, and is given to nobody.

A relay that sees a peer at 192.0.2.7, port 50,000, sends `00000000 6a3b2c80 | 00000000 00000000 0000ffff c0000207 | c350` at time `6a3b2c80`.

## Padding

There are four kinds of filling, and no other:

| Where | Size | Sender writes | Receiver |
|---|---|---|---|
| After the data in a cell body | 487 − length | random bytes | ignores it |
| After the payload in a CREATE or CREATED unit | 212 or 373 | zeros | refuses anything else |
| DROP cell | a whole cell | a header with length 0, then 487 random bytes | discards it |
| PADDING link message | 505 | zeros | discards it, whatever the bytes |

- **DROP** (`04 00 0000 0000`) has no answer, counts against no window and changes no state. It may be sent by either end at any point where a new message may start.
- **PADDING** may be sent by either side once `link.md` allows messages other than LINK_AUTH and NETINFO. With its header it has the size of a cell.
- **In this version no one pads to hide traffic.** No sender sends PADDING. DROP is sent only for the rule in section SENDME, and to keep a quiet circuit open where another specification asks for that. Receivers accept both from the start, so padding needs no new format later.

## SENDME

A SENDME tells the other end that cells have arrived, and proves it. Its body is 16 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 16 | tag of the acknowledged cell |

`handshake.md`, section CGO, says which 16 bytes of the encryption state are the tag of a cell.

**Window.** Each direction of a circuit has a window of 124 cells between the initiator and the relay end.
- **Counted commands** are DATA, HUB_DATA and SVC_DATA. Every cell of such a message counts, each fragment as one. No other command counts.
- The sender starts at 124, subtracts 1 per counted cell, and sends no counted cell at 0.
- The receiver counts the counted cells it has recognised. At each 31st one (the 31st, 62nd, 93rd and so on) it sends a SENDME with that cell's tag, as the next message it starts, whether or not its application has read the data yet.
- The sender remembers the tag of each 31st counted cell it sent, in order. It never has more than 4 waiting.
- When a SENDME arrives, the sender compares the tag with the oldest one waiting, in constant time. If they match, it removes that tag and adds 31 to the window. If they differ, or if no tag is waiting, it closes the circuit.
- A counted cell that arrives when the receiver has 124 counted cells not yet acknowledged closes the circuit.

The window is fixed in this version. A forwarder does not see it.

**Unpredictable padding.** An initiator knows the keys of the circuit. If it could guess the content of cells it has not received, for example those of a public file, it could compute their tags, acknowledge them unseen, and make a relay queue data without limit. So the relay end makes some cells unguessable:

- Divide the cells that the relay end originates into runs. The first run starts with its first cell, and each run ends with a cell whose tag it will wait for. In every run at least one cell must have 16 or more bytes of random padding, which means a length of 471 or less.
- Any such cell will do, a SENDME or a CONNECTED included. If none has come up, the relay end either limits a DATA message to 471 bytes or sends a DROP cell.
- The fragments of a message may not be interrupted. The relay end therefore checks before it starts a message that contains the end of a run, and sends the DROP cell first.

This works because each tag towards the initiator depends on all earlier cells of that direction. The initiator has no such duty: a relay gains nothing by acknowledging what it has not received.

## Streams

A stream is one TCP connection through an exit, one name lookup, or one directory fetch. It lives inside a circuit and is named by its 16-bit stream id.

**Stream ids.**
- Only the initiator opens streams, with BEGIN, RESOLVE or BEGIN_DIR.
- The first stream id on a circuit is 1. Each later one is larger than all earlier ones. An id is never used twice on a circuit, and after 65,535 the initiator uses another circuit.
- An opening command opens its id, also if the relay end then refuses it with END. Ids may be skipped.
- An opening command whose id is not larger than every id opened before closes the circuit.
- Any other stream command whose id is larger than every id opened so far closes the circuit.
- Any other stream command whose id is not larger than the largest one opened, and is not open now, is discarded. It makes no difference whether the stream is closed, in which case the command may have crossed an END, or whether the id was skipped. The cell of a discarded DATA still counts against the window. After BEGIN with id 1 and BEGIN with id 5, DATA with id 3 is discarded, and DATA with id 6 closes the circuit.
- A circuit has at most 256 open streams. The relay end answers a further one with END, reason RESOURCE_LIMIT.

**Which commands an open stream takes.** "From the start" means from the opening command on, before any answer.

| Opened by | From the initiator | From the relay end |
|---|---|---|
| BEGIN | DATA and END from the start; XOFF and XON once the relay end has sent CONNECTED | CONNECTED, END, XOFF and XON from the start; DATA after its CONNECTED |
| RESOLVE | END from the start | RESOLVED or END; RESOLVED closes the stream as END does |
| BEGIN_DIR | END from the start; DIR_FETCH as `dir.md` says; never XOFF or XON | CONNECTED or END, then as `dir.md` says; never XOFF or XON |

- The relay end sends CONNECTED once. A second one, or DATA from the relay end before it, closes the circuit.
- The initiator may send DATA before it has CONNECTED. The relay end keeps it, within the window, and passes it on once the connection stands. If it then holds more than the limit below, it sends XOFF, also before CONNECTED, and XON when it has passed enough on.
- An END from the initiator before the answer gives the stream up, for example after a timeout. The relay end stops the connection attempt or the lookup, drops the data it holds, and does not answer. An answer that was already on its way is discarded by the rule for ids above.
- A command that does not fit the kind of stream or the table closes the circuit.

**BEGIN.** Body of 6 to 258 bytes:

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 1 | family preference | 4: try IPv4 first; 6: try IPv6 first |
| 1 | 1 | host type | 1: name; 4: IPv4 address; 6: IPv6 address |
| 2 | 2 | port | 1 to 65,535 |
| 4 | 1 | host length | name 1 to 253; IPv4 exactly 4; IPv6 exactly 16 |
| 5 | host length | host | |

- The body ends with the host. Fewer or more bytes close the circuit.
- For host types 4 and 6 the host is the raw address, never text, and the family preference must equal the host type.
- **Malformed addresses.** There is one kind: host type 6 with an address in `::ffff:0:0/96`. An IPv4-mapped address is sent with type 4, and with type 6 it closes the circuit. Every other value of the 4 or 16 bytes is well-formed, `0.0.0.0`, `::`, `::1` and `::8.8.8.8` included. `special_addr` alone decides about it. If it refuses the address, the exit answers END with EXIT_POLICY and the circuit stays.
- The preference is an order, not a filter: the exit may use the other family if the preferred one has no usable address.

**Host names** in BEGIN and RESOLVE:
- 1 to 253 bytes, each one of `A` to `Z`, `a` to `z`, `0` to `9`, `-`, `_` and `.`. International names are sent in their ASCII form.
- Labels between the dots have 1 to 63 bytes. There is no empty label, so no dot at the start or the end.
- The last label is not made of digits only and does not start with `0x` or `0X`. Forms like `127.1`, `2130706433` or `0x7f000001`, which some resolvers read as addresses, are therefore no names.
- Upper and lower case mean the same.
- A name that breaks these rules closes the circuit, so a client checks a name before it sends it.
- The exit answers a name whose last label is `caligo`, `alt`, `onion`, `local` or `localhost` with END, reason EXIT_POLICY, and does not look it up. A client never sends one.

**What the exit does with BEGIN.** It takes a name through its resolver once, applies "special_addr" to every address, connects to an address it has checked, and answers CONNECTED. Which ports it accepts is its exit policy (`dir.md`).

**CONNECTED** has no body. The exit does not say which address it used.

**DATA** carries 1 to 487 bytes of the TCP stream. An empty DATA closes the circuit.

**END** closes the stream in both directions, and its sender sends nothing more on it. There is no half-closed stream and no answer to END. Body of 1 byte:

| Reason | Name | Meaning |
|---|---|---|
| 0 | MISC | none of the others |
| 1 | DONE | ordinary end |
| 2 | RESOLVE_FAILED | the name has no address |
| 3 | CONNECT_REFUSED | the destination refused the connection |
| 4 | EXIT_POLICY | the exit does not allow this destination, address or port |
| 5 | TIMEOUT | the destination did not answer in time |
| 6 | NO_ROUTE | the destination is unreachable |
| 7 | RESET | the destination reset the connection |
| 8 | RESOURCE_LIMIT | the relay is out of streams or memory |
| 9 | NOT_DIRECTORY | the relay is no directory cache |

The initiator always sends DONE, whatever the cause, so its reason tells the exit nothing. A receiver treats an unknown reason as MISC.

**RESOLVE.** Body of 2 to 254 bytes: host length (`u8`, 1 to 253), then a host name of that length. Addresses cannot be looked up, and there is no reverse lookup.

**RESOLVED.** Body of 2 + 20 × count bytes:

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 1 | status | 0 OK, 1 NOT_FOUND, 2 FAILED |
| 1 | 1 | count | 1 to 16 with status 0, else 0 |
| 2 + 20 × i | 16 | address number i | any 16 bytes; an exit writes IPv4 mapped |
| 18 + 20 × i | 4 | time to live in seconds | 300 or 3,600 |

- The exit sends 300 for a real value of 300 or less and 3,600 for anything larger, so the answer does not show how long a name has been in its cache.
- With more than 16 addresses it sends the first 16.
- A wrong size, status, count or time to live closes the circuit.
- **No address is malformed.** Whatever the 16 bytes are, they never close the circuit and never spoil the other addresses of the answer. The client gives each address to `special_addr`, drops it if it is refused, and otherwise uses the address that `special_addr` returns.

**XOFF and XON** hold back one stream when its reader is slower than the circuit. Both have no body. They exist only on streams that BEGIN opened. A directory stream needs none, because the size limit of `dir.md` bounds what its reader holds; the rules here do not apply to it.
- A receiver that holds more than 60,388 bytes (124 × 487) of a stream for its application sends XOFF. When it holds 30,194 or less again it sends XON.
- After XOFF the sender sends no DATA on that stream until XON. END is still allowed.
- XOFF and XON alternate, XOFF first. One that comes out of turn closes the circuit.
- At most 124 cells can be on their way when XOFF is sent. The 125th DATA cell that arrives for the stream after its receiver sent XOFF, and before it sends XON, closes the circuit. One stream therefore never holds more than 121,263 bytes (249 × 487).

## End-to-end packet

Two peers of a session, or a client and a service, protect what they send each other with a layer that no relay can remove. One packet is the body of one HUB_DATA message, or one entry of the list in an SVC_DATA body (`hub.md`, section Service hubs):

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | nonce, `u64` |
| 8 | n | ciphertext, as long as the plaintext |
| 8 + n | 16 | Poly1305 tag |

- The layer adds 24 bytes. A packet is at least 24 and at most 1,461 bytes, so it fits in three cells and holds at most 1,437 bytes of plaintext. One cell holds up to 463 bytes of plaintext.
- A receiver refuses a shorter or longer packet before it does anything with the nonce or the key.
- The relay in the middle checks only the size of the message. It cannot check the packet.
- Keys, the meaning of the nonce, the replay window and the frames inside the plaintext are in `game.md`. A bad tag or a replayed nonce drops the packet. It does not close the circuit, because the peer, not the relay, may have sent it.

## RO chunking

A message on a reliable ordered (RO) channel can be up to 1 MiB, and a frame can be no longer than 1,429 bytes: 1,461, less the 24 bytes of the end-to-end layer and the 8-byte frame header. A long message is therefore sent as chunks, one per frame. `game.md` section Framing defines the header (channel, kind, sequence, length). This section defines one bit of it, MORE_CHUNKS, bit 7 (`0x80`) of the kind byte at frame offset 1.

**Sender.**
- Every chunk except the last carries exactly 1,429 bytes and has MORE_CHUNKS set.
- The last chunk carries the remaining 1 to 1,429 bytes and has it clear. A message whose size is a multiple of 1,429 ends with a full chunk.
- A message of 1,429 bytes or less is one chunk with MORE_CHUNKS clear. There are no empty messages, so no chunk has length 0.
- The chunks of a message have consecutive sequence numbers on their channel, and no chunk of another message on that channel comes between them. Frames of other channels may.
- A message has at most 1,048,576 bytes: at most 734 chunks, the last of a full-size message with 1,119 bytes.

**Receiver.** It takes the chunks of a channel in the order of their sequence numbers; `game.md` says how gaps and repeats are handled. For each chunk:

1. A length above 1,429, or MORE_CHUNKS with a length other than 1,429, is an error.
2. A length of 0 is an error.
3. If the bytes so far plus this chunk exceed 1,048,576, it is an error.
4. If the bytes would exceed a memory cap of `game.md`, the chunk is not acknowledged and not kept. This is not an error: the sender sends it again later.
5. Only now is memory for this chunk reserved, by an allocation that may fail, and the chunk appended. The buffer is never sized for a message in advance.
6. Without MORE_CHUNKS the message is complete and is delivered.

An error ends the session with that peer, as `game.md` says. MORE_CHUNKS on a frame of any other channel type is an error too. The vectors are in `vectors/game/ro-chunks.json`.

## TLV

Configuration blobs are lists of typed values. A blob is a version byte followed by items, with nothing after the last one:

| Offset | Size | Field | Allowed values |
|---|---|---|---|
| 0 | 1 | version | 1 |
| 1 | | items | none or more |

An item:

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | type, `u16` |
| 2 | 2 | length of the value, `u16`, 0 to 65,535 |
| 4 | length | value |

- **Order.** Types strictly ascend from item to item, so every type appears at most once and a set of values has exactly one encoding. A value that can occur several times is one item whose value is a list.
- **Unknown types.** If bit 15 of the type (`0x8000`) is clear, a decoder that does not know the type refuses the blob. If it is set, the decoder skips the item.
- **Values.** The document that assigns a type fixes the layout and the exact size of its value. Integers have a fixed width. Text is UTF-8 without a terminator. A value of any other size, or with content that is not allowed, refuses the blob.
- **Missing types.** The document that assigns the types says which are required and what the default of the others is.
- **Size.** A blob has at most 65,536 bytes unless the document that uses it sets a lower limit.

A decoder checks, in this order: the blob is not over the limit; the version is there and is 1; then for each item at least 4 bytes are left, the type is above the previous one, the length is at most what is left after the header, and the type is known or has bit 15 set. Any failure refuses the whole blob. It reserves no memory from a length before that length has been checked, and it does not recurse: a TLV value never holds another TLV list.

Example: version 1, type 1 with the `u16` value 60, type `0x8002` with the byte 7: `01 0001 0002 003c 8002 0001 07`.

## special_addr

`special_addr` is the one module in `caligo-wire` that decides whether an address may be the destination of a stream. An exit without it would be a door into the network it stands in, and a client without it could be pointed at the user's own devices.

**Decision.** The input is a 16-byte address, or a 4-byte IPv4 address, and a list of extra networks from the relay's configuration. The result is "refused" or the address to connect to. Every input of 16 or 4 bytes gets one of these two results: this module knows no malformed address. In this order:

1. **Unmap.** An address in `::ffff:0:0/96` (IPv4-mapped) or `::/96` (IPv4-compatible) becomes the IPv4 address in its last 4 bytes. This turns `::1` and `::` into `0.0.0.1` and `0.0.0.0`, which step 2 refuses.
2. **IPv4.** Refuse an address in any block of the IPv4 table.
3. **IPv6.** Refuse an address outside `2000::/3`, and one in any block of the IPv6 table.
4. **Extra networks.** Refuse an address in any configured network. IPv4 networks are compared with the unmapped address.
5. Accept, and return the unmapped address. Whoever asked connects to that address and to no other form of it.

**IPv4 blocks refused:**

| Block | Use |
|---|---|
| `0.0.0.0/8` | "this network" |
| `10.0.0.0/8` | private |
| `100.64.0.0/10` | carrier-grade NAT |
| `127.0.0.0/8` | loopback |
| `169.254.0.0/16` | link-local, cloud metadata |
| `172.16.0.0/12` | private |
| `192.0.0.0/24` | IETF protocol assignments, whole block |
| `192.0.2.0/24` | documentation |
| `192.88.99.0/24` | former 6to4 relays |
| `192.168.0.0/16` | private |
| `198.18.0.0/15` | benchmarking |
| `198.51.100.0/24` | documentation |
| `203.0.113.0/24` | documentation |
| `224.0.0.0/4` | multicast |
| `240.0.0.0/4` | reserved, with the broadcast address |

**IPv6 blocks refused:** everything outside `2000::/3`, and inside it the first four rows. The other rows are already outside `2000::/3`. They are named because each needs a test of its own.

| Block | Use |
|---|---|
| `2001::/23` | IETF protocol assignments, whole block; holds Teredo `2001::/32`, benchmarking `2001:2::/48` and ORCHID |
| `2001:db8::/32` | documentation |
| `2002::/16` | 6to4, which hides an IPv4 address |
| `3fff::/20` | documentation |
| `64:ff9b::/96` | NAT64, which hides an IPv4 address |
| `64:ff9b:1::/48` | local-use NAT64 |
| `::ffff:0:0:0/96` | IPv4-translated |
| `100::/64`, `100:0:0:1::/64` | discard-only and dummy prefix |
| `5f00::/16` | segment routing |
| `fc00::/7` | unique local |
| `fe80::/10` | link-local |
| `fec0::/10` | former site-local |
| `ff00::/8` | multicast |

The tables hold every block that the IANA special-purpose registries (IPv4 of 2026-12-08, IPv6 of 2025-10-09) do not mark as globally reachable, plus multicast and the former site-local block. Three choices are stricter than the registries. NAT64 `64:ff9b::/96` is refused although it is marked reachable, because it leads to IPv4 addresses that step 2 would not see. `192.0.0.0/24` and `2001::/23` are refused whole, although a few addresses inside are marked reachable, because none of those is a web server. Blocks the registries mark as reachable, such as `192.31.196.0/24`, are accepted.

**Extra networks.** An exit's configuration must add the exit's own public addresses, the operator's other networks, and the NAT64 prefix of its site if that is not `64:ff9b::/96`. No test can find such a prefix from the address alone.

**Where it applies.**
- **The exit, for BEGIN.** To the address of host types 4 and 6, and to every address a name resolves to. Refused addresses are dropped from the list. If none is left, the exit answers END with EXIT_POLICY.
- **The exit, for RESOLVE.** Refused addresses are left out of RESOLVED. The others are written in the form that step 5 returns, IPv4 mapped. If the name had addresses and none is left, the status is NOT_FOUND.
- **The client, for RESOLVED.** Refused addresses are dropped, whatever the exit says, so a hostile exit cannot send an application to a device in the user's home. If none is left, the lookup has failed. The addresses that a client itself makes up for `.caligo` names never come from the network and are not checked.
- **Not to links.** A client's link to its first relay and a relay's link to another go to addresses from signed documents. On a network with IPv6 only, a client may reach its guard through a NAT64 address.

**One address, three places.** What a decoder and `special_addr` together do with an address, if no extra network is configured. The last column is the check of the field alone; EXTEND then compares the address with the consensus.

| Address | `special_addr` | BEGIN, host type 6 | RESOLVED, at the client | Address-and-port field |
|---|---|---|---|---|
| `::` | refused | END, EXIT_POLICY | dropped | refused |
| `::1` | refused | END, EXIT_POLICY | dropped | refused |
| `::8.8.8.8` | `8.8.8.8` | connects to `8.8.8.8` | used as `8.8.8.8` | refused |
| `::ffff:0.0.0.0` | refused | closes the circuit | dropped | refused |
| `::ffff:127.0.0.1` | refused | closes the circuit | dropped | accepted |
| `::ffff:8.8.8.8` | `8.8.8.8` | closes the circuit | used as `8.8.8.8` | accepted |
| `64:ff9b::808:808` | refused | END, EXIT_POLICY | dropped | accepted |
| `2606:4700::1` | the same | connects to it | used | accepted |

With host type 4, `0.0.0.0` and `127.0.0.1` get END with EXIT_POLICY, and the exit connects to `8.8.8.8`. A RESOLVED with status 0 and the addresses `::1` and `2606:4700::1` therefore gives the client one address, and the circuit stays open.

**DNS rebinding.** A name may resolve to a public address at the check and to a private one at the connection. Three rules prevent it:
- The exit resolves a name once per BEGIN. It connects only to addresses from that answer that passed the check, by address, never by handing the name to a function that resolves again.
- If it races several addresses or tries them in turn, each one has passed the check itself.
- It does not follow redirects or read the data in any way that would make it connect elsewhere.

**There is no exception for tests.** No flag, build or network root turns a block off. A test network gives its web server an address that `special_addr` accepts, inside a network namespace that has no route out.

## Redacting types

An identifier that is printed by accident ends up in a log. So `caligo-wire` wraps each kind of identifier in its own type, and the type does not print its value. Every crate passes these types around, and never the plain bytes or strings.

| Type | Holds | Size |
|---|---|---|
| `Address` | an IP address, with or without a port: of a client, a relay or a destination | 4 or 16, port 2 |
| `HostName` | a host name from BEGIN or RESOLVE, or from the SOCKS front end | 1 to 253 |
| `RelayId` | a relay's identity fingerprint | 32 |
| `SessionId` | a game session id | 16 |
| `Cookie` | the cookie of a hub or a service hub | 32 |
| `Pseudonym` | a player's per-game pseudonym | 32 |
| `ServiceAddress` | a `.caligo` address in its raw form | 59 |

- **Printing.** Every way of formatting such a value (in Rust `Display` and `Debug`, the alternate forms included) gives exactly the 10 characters `[scrubbed]`: no length, no prefix, no hash of the value. A structure that contains one prints `[scrubbed]` in its place. The types have no hexadecimal formatting and no serialisation traits.
- **Access.** The value comes out only through a method named `expose`, so a search for that word finds every place that uses it. Encoders use it. Log, error and panic messages never do.
- **Comparison.** `Cookie` compares in constant time, and its memory is erased when it is dropped.
- **Errors.** A decoder error names the kind of failure and the field. It never holds bytes of the input.
- **Tests.** The Cargo feature `test-unredacted` makes the types print their value in hexadecimal or as an address, for test output. Only development dependencies turn it on, and the crate does not compile with the feature in a build without debug assertions.
- Slots, stream ids and QUIC connection ids are short-lived and local. They are not wrapped, but no log above debug level contains them.

The types are the first guard. The GPL programs also log through `caligo-trace`, which removes addresses from finished lines.

## No client clock

A clock that is a few seconds wrong is a fingerprint. No message in Caligo therefore carries a time that a client, a player, a host or a service has read from its own clock. These are all the times on the wire:

| Field | Whose clock |
|---|---|
| Certificate window and timestamp in LINK_AUTH | the relay's |
| Validity of the TLS certificate, in full hours | the relay's (`link.md`) |
| Timestamp in NETINFO | the relay's; always 0 from a client or service |
| Time in the signed answers of a meeting relay | the relay's (`hub.md`) |
| Validity times in directory documents, and valid-after in a selection snapshot, which is copied from one | the authorities' (`dir.md`, `hub.md`) |
| Expiry times in registrations, tickets, HUB_HOST_CHANGE and HUB_QUERY | the studio's `caligo-admit` (`hub.md`) |

- The rule covers everything a clock can be computed from: a time zone, an uptime, a boot time, a local date, or a random value that contains a time.
- A client or a host that repeats a time from a signed document, such as the expiry in its ticket or valid-after, sends it unchanged. That is allowed.
- The time to live in RESOLVED is a duration with two possible values, and an exit sends it.
- A new message, or a new field, that needs a time gets it from a relay, an authority or a studio.

## Decoder rules

These hold for every decoder in this file, and for the bodies that other files define.

1. **Lengths first.** A decoder checks that the bytes are there before it reads them, and checks a length field against its allowed range and against the bytes left before it uses it. It checks the size of a whole message before any field in it.
2. **Exact sizes.** A fixed-size message has exactly its size. Bytes left over after the last field are an error, not an extension.
3. **One encoding.** A value that could be written in two ways has one allowed form. The other is refused, not repaired. Addresses in RESOLVED, and `::a.b.c.d` in BEGIN, are the exception: `special_addr` unmaps them.
4. **No memory on promise.** No allocation is sized by a length field that has not been checked, and none is larger than the maximum given here. Memory grows with the bytes that have arrived.
5. **Unknown is refused.** Unknown commands, link message types, flags, enumeration values and versions are errors. The exceptions are few and written where they apply: a circuit close code (NONE), an END reason (MISC), a TLV type with bit 15 set (skipped), and the padding of a cell (ignored).
6. **Reserved bits** are 0 when sent and refused when not 0.
7. **Whole or nothing.** A message changes no state and starts no action before all of it has been checked. A refused message has no effect but the refusal.
8. **No panics.** No input makes a decoder panic, overflow, recurse without bound, or loop without consuming input.
9. **Constant time** for every comparison that involves a tag, a MAC, a cookie or another secret.
10. **Quiet errors.** The other side learns the close code and nothing else. A local error names the field, never its content.
11. **Encoders obey the same table.** An encoder given a value that a decoder would refuse returns an error and writes nothing. For every accepted input, encoding the decoded value gives back the same bytes, the ignored padding of a cell excepted.

**Maximum sizes.** Nothing larger is ever buffered as one piece:

| Unit | Bytes |
|---|---|
| Cell | 509 |
| Data in one cell | 487 |
| CREATE or CREATED unit | 1,527 |
| Relay message after reassembly | its row in "Relay commands", never above 16,384 |
| Link message with its header | 10,742 |
| End-to-end packet | 1,461 |
| RO chunk | 1,429 |
| RO message | 1,048,576 |
| TLV blob | 65,536 |

**What closes what:**

| Fault in | Consequence |
|---|---|
| a link message | the link closes, with all its circuits |
| a CREATE or CREATED unit, a relay message header, a fragment, a message body | the circuit closes; the link and its other circuits stay |
| an end-to-end packet | the packet is dropped |
| a frame or RO chunk inside a valid end-to-end packet | the session with that peer ends |
| a TLV blob | the blob is refused |

**Test vectors.** Vectors for these layouts are in `vectors/wire/`, in the format of `vectors/schema/vector.schema.md`. For every layout they hold at least one accepted message and one refused message per rule. They include every row of the timestamp table in "LINK_AUTH" and of the address table in "special_addr".
