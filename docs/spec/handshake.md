# Circuit handshake and per-hop crypto

How a client agrees on keys with one relay of a circuit, and how those keys protect cells. The handshake is ntor v3 with a one-time ML-KEM-768 key added in the PQ-TR shape of Tor proposal 355. The per-hop crypto is Counter Galois Onion (CGO), exactly as Tor proposal 359 defines it.

Defined elsewhere:

- Byte layouts of CREATE, CREATED, EXTEND, EXTENDED, SENDME, cells and relay message headers, and the circuit close codes: `docs/spec/wire.md`.
- The identity fingerprint, the signature rule and everything about links: `docs/spec/link.md`.
- Where a client finds a relay's onion key: `docs/spec/dir.md`.
- The hub messages that use the transcript hash: `docs/spec/hub.md`.

## Sources

| Source | Version read | Used for |
|---|---|---|
| Tor proposal 355, "Options for postquantum circuit extension handshakes", status Informational | torspec commit `d585250899737ca00385742fee3bb64251993db6`, 2025-03-31 | The PQ-TR shape: a single-use KEM key from the client, a ciphertext from the relay, and the KEM secret and both new messages in every digest and KDF input |
| Tor proposal 332, "Ntor protocol with extra data, version 3", status Closed | torspec commit `b74a68361735b4a7c60ed395f417d22914986ae2`, 2023-11-09 | The ntor v3 formulas and test vector |
| Tor proposal 359, "Counter Galois Onion, Updated", status Open | torspec commit `bfb668fd4ab0b01ce10e2fa27db3e3c878fcdcf9`, 2025-11-20 | CGO |
| Arti, `crates/tor-proto` | commit `02a2bccb71457d19ddcc9c973badcac5598fd492`, copy in `vectors/external/arti/` | CGO and ntor v3 test vectors |
| FIPS 203 | August 2024 | ML-KEM-768 |
| RFC 7748 | January 2016 | X25519 |

All were read on 2026-12-22 (UTC). Proposal 355 compares options and fixes no bytes. The bytes below are Caligo's own composition, so no Tor implementation interoperates with it.

## Notation

| Symbol | Meaning |
|---|---|
| `a \| b` | Concatenation |
| `"text"` | The ASCII bytes, with no terminator |
| `LP(s)` | The length of `s` as 8 bytes big-endian, then `s`. This is ENCAP of proposal 332. `LP("")` is 8 zero bytes |
| `H(s, t)` | `SHA3-256(LP(t) \| s)`, 32 bytes |
| `MAC(k, s, t)` | `SHA3-256(LP(t) \| LP(k) \| s)`, 32 bytes |
| `KDF(s, t, n)` | The first `n` bytes of `SHAKE256(LP(t) \| s)` |
| `X25519(k, u)` | RFC 7748 section 5, with its clamping of `k` and its masking of the top bit of `u` |

Integers are big-endian. Every key, point and ciphertext enters a hash as the exact bytes that were sent or published, never re-encoded.

| Value | Bytes | What it is |
|---|---|---|
| `ID` | 32 | The relay's identity fingerprint, `docs/spec/link.md` |
| `b`, `B` | 32, 32 | The relay's onion key pair (X25519) |
| `x`, `X` | 32, 32 | The client's one-time X25519 key pair |
| `y`, `Y` | 32, 32 | The relay's one-time X25519 key pair |
| `DK`, `EK` | 2,400, 1,184 | The client's one-time ML-KEM-768 key pair |
| `CT`, `SS` | 1,088, 32 | The ML-KEM-768 ciphertext and shared secret |
| `MAC`, `AUTH` | 32, 32 | The client's and the relay's authenticator |

## Client message

The client knows `ID` and `B` from the consensus documents it has accepted. If they have expired, it uses them for one thing only: a 1-hop directory circuit to one of its guards (`docs/spec/dir.md`, section BEGIN_DIR). Before its first consensus it takes `ID` and `B` from the fallback list (`docs/spec/dir.md`), for a 1-hop directory circuit only. A client that has dropped the documents it kept counts as a client before its first consensus. It uses no other source for `B`, and never one that a relay hands it.

1. Make a fresh `x` from the OS random generator, and `X = X25519(x, 9)`.
2. Make a fresh ML-KEM-768 key pair with FIPS 203 `ML-KEM.KeyGen`: `(EK, DK)`.
3. Compute `Bx = X25519(x, B)`. If it is all zero, stop: the listed key is unusable.
4. Compute the message key and the authenticator:

```text
secret_input_phase1 = Bx | ID | X | B | PROTOID | LP("")
phase1_keys         = KDF(secret_input_phase1, PROTOID ":kdf_phase1", 64)
MAC_K1              = phase1_keys[32..64]
MAC                 = MAC(MAC_K1, ID | B | X | EK, PROTOID ":msg_mac")
```

5. Send the CREATE payload with the fields `ID | B | X | MAC | EK` (1,312 bytes after its length field).

These are the phase 1 formulas of proposal 332 with an empty verification string and with `EK` as the message. Two things differ from the proposal, on purpose:

- `EK` is sent in the clear. It is a one-time public key and hides nothing, so the encryption key `phase1_keys[0..32]` is computed and thrown away, and the handshake needs no AES-256-CTR.
- `MAC` comes before `EK` on the wire, so that the ntor fields stay together. The input order of the formula is unchanged.

There is no field for client data ("extra data" in proposal 332). Such data would have no forward secrecy and no post-quantum secrecy. A client that wants to tell the relay something sends a relay message after the handshake.

`x`, `DK` and `MAC_K1` are secrets. A pair `(x, DK)` is used for one CREATE only. A client that retries, with the same relay or another, makes both again.

## Relay reply

The relay runs these steps in this order. A failure of step 1 closes the circuit with PROTOCOL. A failure of any other step closes it with HANDSHAKE_FAILED, always the same code, so the answer does not say which check failed. No reply is sent and no key is kept.

1. The CREATE unit decodes by the rules of `docs/spec/wire.md`.
2. `ID` equals the relay's own fingerprint.
3. `B` equals the relay's current onion public key, or the previous one while it is still accepted ([Onion key rotation](#onion-key-rotation)).
4. `Xb = X25519(b, X)` is not all zero.
5. Compute `MAC_K1` as the client does, with `Xb` for `Bx`, and compare the expected `MAC` with the received one in constant time. They are equal.
6. `EK` passes the encapsulation key check of FIPS 203 section 7.2: its length, and the modulus check that each decoded coefficient is below 3,329 (libcrux `mlkem768::validate_public_key`).
7. Make a fresh `y`, `Y = X25519(y, 9)` and `Xy = X25519(y, X)`. `Xy` is not all zero.
8. Run FIPS 203 `ML-KEM.Encaps(EK)` with fresh randomness: `(SS, CT)`.
9. Derive `AUTH`, `HS_HASH` and `KEYSTREAM` as in [Key derivation](#key-derivation).
10. Send the CREATED payload with the fields `Y | AUTH | CT` (1,152 bytes after its length field), and install the CGO state.
11. Erase `y`, `Xy`, `Xb`, `SS` and every intermediate value.

The client runs these steps on receiving CREATED or EXTENDED, with the same two close codes:

1. The message decodes by the rules of `docs/spec/wire.md`.
2. `Yx = X25519(x, Y)` is not all zero.
3. `SS = ML-KEM.Decaps(DK, CT)`. FIPS 203 decapsulation has no error result for a ciphertext of the right length. A wrong ciphertext gives an unrelated `SS`, and step 4 then fails.
4. Compute `AUTH` as the relay does, with `Yx` for `Xy` and `Bx` for `Xb`, and compare it with the received one in constant time. They are equal.
5. Only now compute `KEYSTREAM` and `HS_HASH`, and install the CGO state.
6. Erase `x`, `DK`, `Bx`, `Yx`, `SS` and every intermediate value, also when a step failed.

A client treats a circuit whose CREATED or EXTENDED failed as failed for good. It sends nothing more on it.

**Replays.** A relay keeps no record of past client messages. A replayed CREATE gets a new `Y` and `CT`, and whoever replayed it cannot derive the keys. It costs the relay one handshake, which the limits of the relay bound.

**Later hops.** For hop 2 and beyond the same CREATE payload travels in EXTEND and the same CREATED payload in EXTENDED. The relay that receives EXTEND copies the payload unchanged and takes no other part in the handshake. It cannot verify `MAC`, `AUTH` or any key. What it does check, and the close codes for that, are in `docs/spec/wire.md`, section EXTEND. It uses only a link on which LINK_AUTH has proved the fingerprint named in EXTEND (`docs/spec/link.md`).

## Transcript

```text
TRANSCRIPT = ID | B | X | MAC | EK | Y | CT        2,432 bytes
HS_HASH    = H(TRANSCRIPT, PROTOID ":transcript")     32 bytes
```

`TRANSCRIPT` is everything both messages carried, in wire order, except the two length fields and `AUTH`, which is computed from it. All seven fields have a fixed length, so the concatenation has one reading.

`HS_HASH` is the **transcript hash** of the hop. Other specs bind signatures to it, so that a signature made for one circuit is worthless on another.

- It is not secret. The hop before the relay sees every field of it. Use it as a value to sign, never as a key.
- It is fresh for each handshake as long as the client or the relay is honest, because each contributes a one-time key.
- The client uses it only after `AUTH` has verified.

## Key derivation

Both sides, with `Xy = Yx` and `Xb = Bx`:

```text
secret_input  = Xy | Xb | ID | B | X | Y | PROTOID | LP("")
ntor_key_seed = H(secret_input, PROTOID ":key_seed")
verify        = H(secret_input, PROTOID ":verify")

AUTH      = H(verify | SS | TRANSCRIPT | PROTOID | "Server", PROTOID ":auth_final")
KEYSTREAM = KDF(ntor_key_seed | SS | TRANSCRIPT, PROTOID ":kdf_final", 180)
```

`secret_input`, `ntor_key_seed` and `verify` are the formulas of proposal 332. The last two lines are Caligo's combiner. `KEYSTREAM` is SHAKE256 over the ntor v3 secret, the ML-KEM secret and the whole transcript, so an attacker has to break both X25519 and ML-KEM-768 to learn it. `AUTH` covers the same values, so a relay that answers must also have the `SS` that the client will compute.

The inputs of the combiner are fixed-length: 32, 32 and 2,432 bytes.

`KEYSTREAM` is cut in the order of proposal 359:

| Offset | Bytes | Value |
|---|---|---|
| 0 | 64 | `K` forward (client to relay): `KB` 16, `KU` 16, `K` of the PRF 16, `B` of the PRF 16 |
| 64 | 16 | `N` forward |
| 80 | 64 | `K` backward (relay to client), split the same way |
| 144 | 16 | `N` backward |
| 160 | 20 | `KH`, the binding value of proposal 359 |

There is no server message to encrypt, so proposal 332's `ENC_KEY` does not exist here and the first byte of `KEYSTREAM` is the first byte of the forward key.

Nothing in Caligo uses `KH`. Its place stays reserved so that the layout is the proposal's. An implementation may stop at 160 bytes, because SHAKE256 output does not depend on the length that is read.

## Labels

**Naming scheme**, for every Caligo spec. A label is ASCII, `caligo-<purpose>-v<digit>`, with no terminator.

- `<purpose>` holds lower-case letters, digits and hyphens. The sequence `-v<digit>` occurs once in a label, at its end, so no label is the beginning of another.
- The digit is the version byte that every signed or hashed message carries.
- A signed message, and the input of a plain hash, starts with the raw label. Fixed-length fields follow in the order the spec gives. A field of variable length goes in as `LP(field)`.
- A new purpose, a new field, a new order or a new length means a new label. This holds from the first code or published vector on that uses the label. Until then no older message exists that could be confused with the new one, and a spec may still change the message under the same label. `caligo-link-auth-v1` got its field `peer` in this way.
- Each label is defined in one spec.

**Labels of this spec.** `PROTOID` is `"caligo-circuit-v1"`, 17 bytes. The tweaks are `PROTOID`, a colon and a name, as in proposal 332:

| Tweak | Function | Used for |
|---|---|---|
| `caligo-circuit-v1:kdf_phase1` | KDF | `phase1_keys` |
| `caligo-circuit-v1:msg_mac` | MAC | `MAC` |
| `caligo-circuit-v1:key_seed` | H | `ntor_key_seed` |
| `caligo-circuit-v1:verify` | H | `verify` |
| `caligo-circuit-v1:kdf_final` | KDF | `KEYSTREAM` |
| `caligo-circuit-v1:auth_final` | H | `AUTH` |
| `caligo-circuit-v1:transcript` | H | `HS_HASH` |

A tweak is not a label and never starts a hash input raw. It always goes in as `LP(tweak)`, whose first byte is 0, while a raw label starts with `c`. The two kinds of input therefore never collide.

`docs/spec/link.md` defines `caligo-identity-v1`, `caligo-signing-key-v1`, `caligo-link-auth-v1` and the TLS exporter label.

## CGO

Every relay cell on every hop uses CGO as proposal 359 defines it at the commit named above. There is no other relay cipher and no negotiation.

### Parameters

| Name | Value | Meaning |
|---|---|---|
| `UH` | POLYVAL (RFC 8452), input padded with zeros to a multiple of 16 | Universal hash |
| `ENC_BC` | AES-128 | Block cipher |
| `MSG_LEN` | 509 | Cell: tag 16, body 493 |
| `BLK_LEN` | 16 | Block, tag and nonce |
| `KLEN_UH`, `KLEN_BC` | 16, 16 | |
| `KLEN_ET`, `KLEN_PRF` | 32, 32 | |
| `KLEN_UIV` | 64 | `J = (KB, KU)`, then `S = (K, B)` |
| `HLEN_UIV` | 17 | Previous tag 16, additional data 1 |
| `TLEN_ET` = `MLEN_UH(KU)` | 510 | `HLEN_UIV` + 493 |
| `INLEN_PRF` = `MLEN_UH(B)` | 16 | |
| `n0` | 493 | PRF output for `t = 0` |
| `n1` | 80 | PRF output for `t = 1` |
| `C` | 31 | Counter offset for `t = 1`, in blocks |
| `AD` | the byte `0x03` | Additional data |

`AD` is the one value the proposal leaves to the cell format: it is the command of the cell that carries the relay message, RELAY or RELAY_EARLY. A Caligo circuit has its own QUIC stream and its cells have no command, so `AD` is always `0x03`, Tor's number for RELAY.

### Functions

`^` is exclusive or. `CTR_n(K, V)` is the first `n` bytes of `AES(K, V) | AES(K, V+1) | ...`, with `V` a 128-bit big-endian counter.

```text
ENC_ET((KB,KU), T, M) = UH(KU,T) ^ AES-ENC(KB, M ^ UH(KU,T))
DEC_ET((KB,KU), T, M) = UH(KU,T) ^ AES-DEC(KB, M ^ UH(KU,T))

PRF((K,B), T, t) = CTR_nt(K, MASK(UH(B,T)) + t * 31)
MASK(v)          = v with the low six bits of its last byte cleared

ENC_UIV((J,S), H, (XL,XR)):  YL = ENC_ET(J, H | XR, XL);  YR = XR ^ PRF(S, YL, 0);  return (YL,YR)
DEC_UIV((J,S), H, (YL,YR)):  XR = YR ^ PRF(S, YL, 0);  XL = DEC_ET(J, H | XR, YL);  return (XL,XR)
UPDATE_UIV((J,S), N):        (J' | S' | N') = PRF(S, N, 1);  return ((J',S'), N')
```

The client always uses `DEC_UIV` and the relay always uses `ENC_UIV`, in both directions. `ENC_UIV` is the non-malleable one. Swapping them removes the protection against tagging.

### State and algorithms

Each hop has two independent states, forward and backward. A state is `(K, N, T')`: `K` and `N` from `KEYSTREAM`, and `T'` starts as 16 zero bytes.

| Operation | Steps |
|---|---|
| Client originates `M` for hop `d`, forward states | `T = N_d`, `C = M`. Apply layer `d`, then set `(K_d, N_d) = UPDATE_UIV(K_d, N_d)`. Then apply layers `d-1` down to 1 |
| One client layer, forward | `(t, c) = DEC_UIV(K, T' \| AD, (T, C))`; `T' = T`; the result is `(t, c)` |
| Relay receives `(T, C)`, forward state | `(T, C) = ENC_UIV(K, T' \| AD, (T, C))`; `T' = T`. If `T = N`, the cell is for this relay: `C` is the body, and `(K, N) = UPDATE_UIV(K, N)`. Otherwise it forwards `(T, C)` |
| Relay originates `M`, backward state | `(T, C) = ENC_UIV(K, T' \| AD, (N, M))`; `(K, N) = UPDATE_UIV(K, T)`; `T' = T`; it sends `(T, C)` |
| Relay forwards `(T, C)` towards the client, backward state | `(T, C) = ENC_UIV(K, T' \| AD, (T, C))`; `T' = T`; it sends `(T, C)` |
| Client receives `(T, C)`, backward states | For `i = 1` to the last hop: `(t, C) = DEC_UIV(K_i, T'_i \| AD, (T, C))`; `T'_i = T`. If `t = N_i`, the cell is from hop `i`: `C` is the body, and `(K_i, N_i) = UPDATE_UIV(K_i, T)`; stop. Otherwise `T = t` and go on |

All comparisons of `T` or `t` with `N` are constant-time. Old keys and nonces are erased when they are replaced.

- **Unrecognised cells.** A client that recognises a cell from no hop, and a relay that does not recognise a cell and has no next hop, close the circuit with PROTOCOL. Once a cell was changed, no later cell of that direction can be recognised either, so there is nothing to recover.
- **One cell length.** The same keys never process a cell of another length than 509 bytes, or additional data of another length than 1 byte.
- **Order.** CGO needs every cell, once, in order. The QUIC stream of the circuit gives that on each link.

### The tag in a SENDME

A SENDME carries the 16-byte tag of the cell it acknowledges. That is `T` after the originator has applied the layer that it shares with the recogniser, and before any other layer. The recogniser reads the same 16 bytes from the cell just before it removes that layer.

| Direction | At the originator | At the recogniser |
|---|---|---|
| Client to hop `d` | `T` after layer `d`, before layers `d-1` to 1 | `T` as hop `d` received it |
| Hop `d` to client | `T` as sent | `T` after layers 1 to `d-1` are removed |

Which cells count, how often a SENDME is sent and the window are in `docs/spec/wire.md`, section SENDME.

### What Caligo leaves out of proposal 359

- Its relay message header. Caligo's 6-byte header is in `docs/spec/wire.md`.
- Subprotocol negotiation, mixed circuits with older relay crypto, and the onion-service parts. End-to-end sessions use Noise.
- Larger AES keys. The proposal names AES-192 or AES-256 as a wish and defines AES-128. If Tor changes it, Caligo follows under a new `PROTOID`.

## Onion key rotation

- A relay makes a new onion key pair every 28 days (2,419,200 s) from the OS random generator.
- From that moment the new key is the current one. The relay publishes it at once, as `docs/spec/dir.md` describes.
- The key it replaces stays accepted for 7 more days (604,800 s) and is then erased. So a relay accepts at most two onion keys, and no onion private key lives longer than 35 days.
- A client uses only the key in the consensus documents it currently accepts, or, for a directory circuit to one of its guards, the key in an expired pair of documents that it has kept (`docs/spec/dir.md`, section BEGIN_DIR). The overlap covers clients whose documents are older than the rotation.
- A relay that suspects its key has leaked makes a new one and erases the old one without an overlap. Clients with older documents then fail with HANDSHAKE_FAILED until they fetch new ones.
- An onion private key is never derived from another key, never reused after a rotation and never used for anything but this handshake.
- Under the test network root of day 1 the consensus is static, so an onion key holds as long as that consensus does. Rotation starts with voting (M1a).

Rotation limits what a stolen onion key is worth. It lets a thief impersonate the relay to new clients until the key is erased. It never opens past circuits.

## Security properties

This section lists what the models of this handshake have to show. Nothing here is proved yet: `models/README.md` says for each model whether it is proved, unchecked or missing.

**Model.** The network belongs to the attacker, who reads, drops, changes and injects messages. A client's `(ID, B)` comes from an authentic list, modelled as a fact that no one can fake. SHA3-256 and SHAKE256 are independent random functions for each tweak. Events, where `tr` is `TRANSCRIPT` and `k` is `KEYSTREAM`:

| Event | When |
|---|---|
| `ClientStart(ID, B, X, EK)` | A client sends CREATE |
| `RelayRun(ID, B, tr, k)` | An honest relay `ID` sends CREATED under its onion key `B` |
| `ClientAccept(ID, B, tr, k)` | A client's check of `AUTH` succeeds |
| `RevealOnion(ID, B)` | The attacker learns `b` |
| `RevealOther(ID)` | The attacker learns the identity, signing and TLS keys of relay `ID` |
| `RevealEphDH(X)`, `RevealEphKEM(EK)` | The attacker learns `x`, or `DK` |
| `DHBroken`, `KEMBroken` | From here on the attacker computes discrete logarithms, or decapsulates without `DK` |

The relay's one-time `y` and its encapsulation randomness are never revealed in this model.

**Lemmas.** The names are the ones that `models/expected/circuit_hs.toml` lists. "Before" means earlier in the trace.

| Lemma | Statement |
|---|---|
| `hs_executable` | There is a trace with `RelayRun(ID, B, tr, k)` and then `ClientAccept(ID, B, tr, k)`, with no reveal and nothing broken |
| `hs_session_key_secrecy` | If `ClientAccept(ID, B, tr, k)` happens and the attacker knows `k`, then before the accept there was `RevealOnion(ID, B)`, `RevealEphDH(X)` or `DHBroken`, or, at any time, both parts of that session were opened: `RevealEphDH(X)` or `DHBroken`, together with `RevealEphKEM(EK)` or `KEMBroken` |
| `hs_relay_authentication` | Injective agreement: each `ClientAccept(ID, B, tr, k)` has its own earlier `RelayRun(ID, B, tr, k)` with the same four values, unless before the accept there was `RevealOnion(ID, B)`, `RevealEphDH(X)` or `DHBroken` |
| `hs_forward_secrecy` | If `ClientAccept(ID, B, tr, k)` happens, no `RevealOnion(ID, B)` happened before it, and nothing is broken and no ephemeral key of the session is revealed at any time, then the attacker never knows `k`, also when `RevealOnion(ID, B)` happens later |
| `hs_passive_secrecy_leaked_onion_key` | If `ClientAccept(ID, B, tr, k)` and `RelayRun(ID, B, tr, k)` both happen, nothing is broken and no ephemeral key of the session is revealed, then the attacker does not know `k`, even when `RevealOnion(ID, B)` came first |
| `hs_key_compromise_impersonation` | `hs_relay_authentication` holds for `(ID, B)` when the attacker has `RevealOther(ID)`, and every key of every other relay, their onion keys included, from the start |
| `hs_no_unknown_key_share` | If `ClientAccept(ID1, B1, tr1, k)` and `RelayRun(ID2, B2, tr2, k)` happen with the same `k`, then `ID1 = ID2`, `B1 = B2` and `tr1 = tr2` |
| `hs_transcript_hash_unique` | Two different `RelayRun` events never have the same `HS_HASH`, and neither do two different `ClientAccept` events |
| `hs_pq_confidentiality` | If `ClientAccept(ID, B, tr, k)` and `RelayRun(ID, B, tr, k)` both happen, and neither `RevealEphKEM(EK)` nor `KEMBroken` does, then the attacker does not know `k`, even when `DHBroken` holds from the start |
| `hs_kem_failure_confidentiality` | If `ClientAccept(ID, B, tr, k)` happens, no `RevealOnion(ID, B)` happened before it, and neither `RevealEphDH(X)` nor `DHBroken` happens at any time, then the attacker does not know `k`, even when `KEMBroken` holds from the start |

`hs_pq_confidentiality` is the recorded-traffic case: the attacker has a Diffie-Hellman oracle, and the messages of the session arrived unchanged.

A symbolic model treats the combiner as a random function. The computational argument that `KEYSTREAM` is secret when either secret is good is separate work with CryptoVerif.

**Not claimed.**

- Relay authentication is classical. An attacker who computes discrete logarithms during the handshake can impersonate a relay. LINK_AUTH covers the first hop against that; later hops have no such cover.
- The relay does not learn who the client is, and the handshake gives it no proof about the client.
- The identity `ID` and the onion key `B` are visible to the hop that forwards the CREATE.
- `hs_transcript_hash_unique` does not make `HS_HASH` secret.
- CGO gets no model here. Its security rests on "Counter Galois Onion (CGO) for Tor: Fast Non-Malleable Onion Encryption" (ePrint 2025/583) and "Secure Onion Encryption and the Case of Counter Galois Onion" (ePrint 2025/2017), and conformance on Arti's vectors.

## Check values

**ntor v3 core.** With `PROTOID` set to `ntor3-curve25519-sha3_256-1`, the verification string and the encrypted message of proposal 332 section X.2 in place of the empty string and `EK`, the formulas above give that vector's `MAC_K1`, `msg_mac`, `key_seed` and `verify`. `vectors/external/arti/` holds the same vector.

**Whole handshake.** Inputs:

- `b`, `B`, `ID`, `x`, `X`, `y`, `Y`: the values of proposal 332 section X.2.
- `EK`, `CT`, `SS`: the values `ek`, `c`, `K` of `vectors/external/CCTV/ML-KEM/intermediate/ML-KEM-768.txt`.

```text
SHA3-256(EK)   704649a5d8034c6224ae18950bd7b979342c03c7499f7bab9cdea742db9e086c
SHA3-256(CT)   8f51465476690de0f2c9df600f7316d969975d0bc74627fb973ab1eb700708f7
MAC_K1         1bc707ab26e917fcf607b46fce4071f2a6d7df21ef3d68190ee3ad02e0f0c252
MAC            1679a8150e63187888dd1e1ce0fea08640946df842c2ef1d9402a6d4b6a44694
ntor_key_seed  9303aa3130518d2875c707b4469a7f29e23f79414b01f8bdd6e9d17c9ce1f703
verify         e32a4de438ec0e14008e6ef5a452f59e071f1fcb4fece77341dfbb965bc9f9f5
AUTH           9967ec8559312d8beb5dd9281b094cf7d0d2d1a7e3d3a3e7a8dd84617c166019
HS_HASH        0079afcf0d4c53791284663ea0cdf7f01b369eaf848dea63835a6b875222be7c
K forward      714aeb35e09e2ad452cce04d521b327cf5743ad6101da517e9a4300b75dacbb8
               b057b3cd1583a21f177a999ce131b1b11d386de52e11d9bfdf28947b7c6a5925
N forward      492b86d812ed30253377d5d36f0b2011
K backward     8c483883f960e28f9ee93467164aa1873cb6f34e45f8fe4863d17b090a290567
               0206f850ffe92b9ab62b9ef618dcd04aed2fb4647089ed55fd9703b5c2f1786a
N backward     db537e3d4c08c374e49fa9fa200caab3
KH             73554dc0b09035823c58ae338d7bacde22f4a95f
```

They come from one script that also reproduced the vector of proposal 332. The vectors in `vectors/` replace them as the reference once two implementations agree.
