# Test vectors

Fixed inputs with the outputs they must give, for every format and every composition of cryptographic primitives in Caligo. An implementation that reproduces them agrees with this one byte for byte.

| Folder | Holds | Specified in |
|---|---|---|
| `external/` | published vectors of others: NIST ACVP, RFCs, Arti, Wycheproof, CCTV | `external/SOURCES.md` |
| `schema/` | the format of our own vector files | `schema/vector.schema.md` |
| `crypto/` | composite keys and signatures, and the other uses of primitives | `docs/spec/link.md`, `docs/spec/handshake.md` |
| `wire/` | cells, relay messages, CREATE and CREATED, link messages, TLV, `special_addr` | `docs/spec/wire.md` |
| `quic/` | QUIC packet protection | `docs/spec/link.md` |
| `wire-image/` | the first flight every client sends | `docs/spec/link.md` |
| `proto/` | the circuit handshake, key schedule, fragmentation, SENDME | `docs/spec/handshake.md`, `docs/spec/wire.md` |
| `netdoc/` | directory documents | `docs/spec/dir.md` |
| `game/` | session ids, the meeting-relay draw, tickets, sessions, RO chunks | `docs/spec/hub.md`, `docs/spec/game.md` |

A folder appears with the first task that adds vectors to it.

## External vectors

The files in `external/` are unmodified copies of what others published, in their own formats. They are never edited, reformatted or converted, and our own vectors never go there. `external/SOURCES.md` gives the origin, the licence and the SHA-256 of each file, and the command that checks them. They are data only: nothing in that folder is built or run.

## Our vectors

Every JSON file outside `external/` follows `schema/vector.schema.md`.

- **Every composition has vectors.** A new label, message or key derivation comes with a file in the same change.
- **Refusals count as much as successes.** For every rule by which a decoder refuses input there is at least one vector that breaks this rule and no other.
- **No secrets.** All keys and nonces in these files are made for the vectors, are public, and are used nowhere else. Addresses are from the documentation blocks, unless a vector is about address rules.
- **Where the outputs come from.** An implementation that writes its own expected values proves only that it has not changed. Each file names in `source` how its values were made. For a composition, the second implementation in `vectors-ref/` is to confirm them.

## Using them in a test

1. Read the file, and fail if it is missing, is not valid JSON, or breaks the schema.
2. Fail if the file has no vectors, and assert the number of vectors that were run, so that a filter that matches nothing cannot pass.
3. For `ok` vectors compare every output byte for byte. For `refused` vectors require the refusal, and compare the reason if the implementation has reasons.
4. Name the vector in the failure message.

## Changing them

A published vector is not changed to make a test pass. If a specification changes, its version label changes as well, the new vectors go into a new file, and the old file is deleted together with the code that implemented the old version. A vector that turns out to be wrong is corrected in a commit that says what was wrong.
