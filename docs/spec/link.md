# Links

A link is one QUIC connection between two Caligo nodes. This file defines its TLS settings, the transport profile `caligo-transport-v1`, the TLS certificate, the relay identity and its keys, and LINK_AUTH, the proof of identity that comes before any payload.

Defined elsewhere:

- The bytes of LINK_AUTH, NETINFO, PADDING and cells, and the table of close codes: `docs/spec/wire.md`.
- The circuit handshake and the naming scheme for labels: `docs/spec/handshake.md`.
- The I/O loop, sockets and timers: `docs/spec/io.md`.
- Who sends ACK_FREQUENCY, with which values, and the tail probe: `docs/spec/game.md`, section Game links.
- The consensus, *now*, and the exchanges on links to authorities: `docs/spec/dir.md`.

**Words.** The **initiator** opened the connection, the **responder** accepted it. The responder is always a relay or an authority. The initiator is a relay, or a **client**: caligod, the SDK, a service, a server-mode game server or the updater. A directory authority behaves like a relay in everything below. `a | b` is concatenation, integers are big-endian, and time is Unix time in seconds.

**Sources.** RFC 9000 and RFC 9001 (May 2021), RFC 8446 (August 2018), RFC 10073 (composite ML-DSA), RFC 8410 (Ed25519 in X.509), FIPS 204 (August 2024), draft-ietf-quic-ack-frequency-07 (the transport parameter only). Library behaviour was read in quinn-proto 0.11.19 and rustls 0.23.49. All were read on 2026-12-22 (UTC).

## TLS settings

Every line is a requirement. "Test" names the test of P2-T3 that covers it.

| Setting | Value | Test |
|---|---|---|
| Version | TLS 1.3 only, inside QUIC version 1 | `wire_image_v1` |
| Key exchange | X25519MLKEM768 (`0x11ec`) only, and one key share for it. Neither side has another group, so there is nothing to downgrade to | `group_only_x25519mlkem768` |
| HelloRetryRequest | Refused on both sides. An initiator always sends the key share, so it never causes one. A responder's rustls still answers a foreign ClientHello that lists the group without a share for it with a HelloRetryRequest, and no setting turns that off. So when the TLS handshake is complete, an endpoint whose rustls reports `HandshakeKind::FullWithHelloRetryRequest` closes the connection. A responder does so before it opens the link stream | `group_only_x25519mlkem768` |
| Cipher suites offered | In this order: `TLS_AES_256_GCM_SHA384` (`0x1302`), `TLS_CHACHA20_POLY1305_SHA256` (`0x1303`), `TLS_AES_128_GCM_SHA256` (`0x1301`) | `wire_image_v1` |
| Cipher suites accepted | The responder picks `0x1302` or `0x1303`, the first of the two in the initiator's order. It never picks `0x1301`. An initiator closes the connection if `0x1301` was picked | `wire_image_v1` |
| Initial packets | AES-128-GCM with the keys of RFC 9001 section 5.2, as QUIC version 1 fixes. This is the only use of the third suite | `rfc9001_initial` |
| Signature scheme | Ed25519 (`0x0807`) only | `tls13_signature_checked` |
| Server certificate | Exactly one, in the form of [Certificate template](#certificate-template) | `tls13_signature_checked` |
| Client certificate | Never requested, never sent | `wire_image_v1` |
| ALPN | `h3`, required on both sides | `wire_image_v1` |
| SNI | None on rung 1 (`enable_sni` false) | `wire_image_v1` |
| Session resumption | Off: the initiator has no session store (`Resumption::disabled`), the responder sends 0 tickets | `wire_image_v1` |
| 0-RTT | Off on both sides. The responder also sends nothing before the TLS handshake is complete | `no_payload_before_auth` |
| Key log, secret extraction | Off | |

The third suite is offered because a TLS 1.3 client without it would stand out, and refused because its 128-bit key is below the level of the rest of the link. From M1b a relay may prefer the faster of the two accepted suites. The initiator's order never changes.

**CertificateVerify.** The initiator checks the TLS 1.3 CertificateVerify signature with the Ed25519 key it cut out of the certificate, by strict verification (`verify_strict`). A failed check ends the TLS handshake. TLS itself says nothing about who the relay is; LINK_AUTH does.

**AEAD limits** (RFC 9001 section 6.6), as `caligo-tls` returns them to quinn-proto:

| AEAD | Packets sealed with one key | Packets that fail to open, per connection |
|---|---|---|
| AES-128-GCM, AES-256-GCM | 2^23 = 8,388,608 | 2^52 |
| ChaCha20-Poly1305 | No limit below the 2^62 packet numbers (`u64::MAX`) | 2^36 |

- An endpoint updates its key before the first limit. quinn-proto starts the update 10,000 packets early, and makes a first one after 10 to 1,000 packets (`key_update_before_limit`).
- At the second limit, or at the first if no update was possible, the connection closes with the QUIC error AEAD_LIMIT_REACHED and no further packet is processed (`integrity_limit_closes`, `aead_limits_rfc9001`).

**Address-validation tokens** are off, because a token that is used again links two connections (`no_new_token_replay`):

- Every initiator sets `ClientConfig::token_store` to `NoneTokenStore`. A NEW_TOKEN from a modified relay is dropped and never sent back.
- Every responder sets `ValidationTokenConfig` to `sent` 0 with `NoneTokenLog`, and accepts no such token.
- Both hold whatever crate features are on.
- A Retry token belongs to one connection attempt. Every initiator answers a Retry. Relays send Retry only under load, from M1a on.

**Migration** is off. The responder sets `migration(false)`, which also sends `disable_active_migration`. When an initiator's address changes, it opens a new connection.

## Transport profile

The profile is named `caligo-transport-v1`; in the consensus it is `transport-profile` 1, the only value in this version. A change to any value of this section that the other side or an observer can see is a new profile, and the whole network changes with a protocol version. No build, platform, lane or option changes a value.

### First flight

An observer can compute the keys of a QUIC Initial and read the ClientHello. So every initiator, relays included, sends the same first flight up to its random fields.

**Packets.** Version 1. Source and destination connection ID of 8 random bytes each. No token, unless it answers a Retry. The ClientHello does not fit one packet and goes out in two Initial packets, each in its own UDP datagram of 1,200 bytes.

**ClientHello.** Legacy version `0x0303`, empty session id, null compression, the three suites above, and exactly these extensions:

| Extension | Content |
|---|---|
| 5 status_request | OCSP, empty lists |
| 10 supported_groups | X25519MLKEM768 |
| 11 ec_point_formats | uncompressed |
| 13 signature_algorithms | Ed25519 |
| 16 ALPN | `h3` |
| 23 extended_master_secret | empty |
| 43 supported_versions | TLS 1.3 |
| 45 psk_key_exchange_modes | psk_dhe_ke |
| 51 key_share | one share, 1,216 bytes |
| 57 quic_transport_parameters | next table |

These are what rustls 0.23.49 sends with the settings above. Its extension order is random for each connection.

**Transport parameters:**

| Id | Parameter | Value |
|---|---|---|
| `0x01` | max_idle_timeout | 120,000 ms |
| `0x03` | max_udp_payload_size | 1,472 |
| `0x04` | initial_max_data | 4,194,304 (4 MiB) |
| `0x05` | initial_max_stream_data_bidi_local | 126,232 |
| `0x06` | initial_max_stream_data_bidi_remote | 126,232 |
| `0x07` | initial_max_stream_data_uni | 126,232 |
| `0x08` | initial_max_streams_bidi | 80 |
| `0x0e` | active_connection_id_limit | 5 |
| `0x0f` | initial_source_connection_id | the 8 random bytes |
| `0xff04de1b` | min_ack_delay | 1,000 µs |
| 31 × N + 27 | one reserved parameter that quinn-proto adds | random id, 0 to 15 random bytes |

- Absent, so at the default of RFC 9000: initial_max_streams_uni (0), ack_delay_exponent (3), max_ack_delay (25 ms).
- Absent, so off: max_datagram_frame_size (no DATAGRAM frames in this profile), grease_quic_bit, disable_active_migration (only a responder sends it).
- quinn-proto writes the parameters in a random order for each connection.

**Random fields.** Two first flights are the same if they are equal after this normalisation, which `vectors/wire-image/client-initial-v1.json` uses: remove packet protection and join the CRYPTO frames; set the connection IDs, initial_source_connection_id, the TLS random and the key share to zero bytes; remove the reserved parameter; sort the extensions and the transport parameters by id. Test: `wire_image_v1`.

**Later packets.** The spin bit is off and random in each packet (`allow_spin` false). There is no keep-alive timer. No version string of a library or of Caligo is ever sent in the clear.

A responder sends the same transport parameters except for its stream and window limits below, disable_active_migration, and those that RFC 9000 requires of a server. They are encrypted, so an observer does not see them.

### Limits per link kind

quinn-proto's defaults are never used.

| Link kind | Circuit streams | Connection receive window | Stream window |
|---|---|---|---|
| Client link of caligod | 128 | 16 MiB | 126,232 |
| Client link of the SDK | slots of the registration + 8, at most 80 | 4 MiB | 126,232 |
| Server-mode link (M2) | 128 + 8 control streams | 8 MiB | 126,232 |
| Relay link | `relay-link-streams`, 8,192 on day 1 | `relay-link-window`, 64 MiB on day 1 | 126,232 |

- **Stream window.** Twice the end-to-end window of 124 cells: 2 × 124 × 509 = 126,232 bytes.
- **What the initiator advertises first** is always the table of the first flight: 4 MiB and 80 streams. After LINK_AUTH has verified, caligod raises its connection window to 16 MiB with `set_receive_window`, and a server-mode initiator (M2) raises its own to 8 MiB in the same way. A relay raises both values to those of a relay link with `set_receive_window` and `set_max_concurrent_streams`. These changes travel inside 1-RTT encryption.
- **What the responder grants.** It cannot tell one client from another, so it grants every accepted link 136 bidirectional streams, the most that a client row allows (128 + 8), and a window of 4 MiB. When the initiator has proved with LINK_AUTH that it is a relay, the responder raises both to those of a relay link.
- **What an endpoint opens.** At most the number of circuit streams in its row, however many the other side grants. A client that needs more opens a second link to the same relay.
- **Unidirectional streams:** 0 on every link.
- **Send window** (local, not on the wire): the connection receive window of the row.
- **Consensus parameters.** `relay-link-streams` is 136 to 65,536. `relay-link-window` is 4,194,304 to 268,435,456 bytes. A higher value applies to open links at once, a lower one to new links only.

### Other settings

| Setting | Value |
|---|---|
| Connection IDs an endpoint issues | 8 random bytes (`RandomConnectionIdGenerator`), not quinn-proto's hashed ones. No lifetime |
| Initial destination connection ID | 8 random bytes (`initial_dst_cid_provider`), not quinn-proto's 20 |
| Congestion control | Cubic (RFC 9438) with quinn-proto's constants |
| `packet_threshold`, `time_threshold` | 3, 9/8 |
| `send_fairness` | on |
| Initial and minimum MTU | 1,200 |
| MTU discovery | on, up to 1,452 |
| ACK settings | Every endpoint advertises min_ack_delay 1,000 µs and obeys ACK_FREQUENCY. Without such a frame the ACK rules of RFC 9000 hold. `docs/spec/game.md` says who sends the frame and with which values. It is sent after the handshake, inside 1-RTT encryption |
| ECN | on. Outgoing packets are marked ECT(0) as quinn-proto asks, the mark of each received packet is passed to it, and CE counts as congestion. quinn-proto turns ECN off on a path that removes the marks |
| DATAGRAM frames | off (`datagram_receive_buffer_size` `None`) |
| Idle timeout | 120 s without a packet from the other side. An endpoint whose link must stay up through silence sends traffic of its own; there is no keep-alive |

### Close codes

A link closes with a QUIC application close whose code is a number of the table in `docs/spec/wire.md`, section Circuit close codes, and whose reason phrase is empty. A link uses: NONE, PROTOCOL, INTERNAL, RESOURCE_LIMIT, IDENTITY, HANDSHAKE_FAILED, TIMEOUT and SHUTDOWN.

- HANDSHAKE_FAILED: a finished TLS handshake that breaks a line of [TLS settings](#tls-settings), such as the suite or a HelloRetryRequest. A TLS failure during the handshake closes with QUIC's own CRYPTO_ERROR.
- IDENTITY: a check of LINK_AUTH that is not about its format. Only a relay or an authority sends it. A client sends NONE for every failed check of LINK_AUTH (section [Checks](#checks)).
- PROTOCOL: a message or stream that this file or `docs/spec/wire.md` does not allow.

## Certificate template

The TLS certificate of a responder is X.509 v3, self-signed with Ed25519, and always 209 bytes of DER. Only four fields vary. It carries no name, address or identity, and is not a statement about the relay.

| Offset | Bytes | Content (hex) | Meaning |
|---|---|---|---|
| 0 | 3 | `3081ce` | Certificate, 206 bytes |
| 3 | 3 | `308181` | TBSCertificate, 129 bytes |
| 6 | 5 | `a003020102` | version 3 |
| 11 | 3 | `020101` | serial number 1 |
| 14 | 7 | `300506032b6570` | signature algorithm Ed25519 |
| 21 | 19 | `3011310f300d06035504030c0663616c69676f` | issuer, CN `caligo` |
| 40 | 4 | `301e170d` | validity, UTCTime of 13 bytes |
| 44 | 13 | varies | notBefore, `YYMMDDHHMMSSZ` |
| 57 | 2 | `170d` | UTCTime of 13 bytes |
| 59 | 13 | varies | notAfter, same form |
| 72 | 19 | `3011310f300d06035504030c0663616c69676f` | subject, CN `caligo` |
| 91 | 12 | `302a300506032b6570032100` | Ed25519 public key follows |
| 103 | 32 | varies | the public key |
| 135 | 7 | `300506032b6570` | signature algorithm Ed25519 |
| 142 | 3 | `034100` | signature follows |
| 145 | 64 | varies | Ed25519 signature over bytes 3 to 134 |

**Making one.** The key pair is fresh. notBefore is the current time rounded down to the full hour, notAfter is 25 hours later. The sender fills the template; no X.509 library is involved.

**Checking one.** The initiator runs no X.509 parser. It checks, on the Certificate message of the TLS handshake:

1. There is one certificate and it is 209 bytes long.
2. Every byte outside the four varying fields equals the template.
3. The public key is bytes 103 to 134.

It then checks CertificateVerify with that key. It ignores notBefore, notAfter and the signature at 145. A wrong clock on either side therefore never breaks TLS, and nothing is lost: CertificateVerify proves that the responder holds the key, and LINK_AUTH proves that the relay uses this key on this very connection.

**Example.** Private key: the 32 bytes of RFC 8032 section 7.1, test 1. notBefore `261223000000Z`, notAfter `261224010000Z`.

```text
3081ce308181a003020102020101300506032b65703011310f300d0603550403
0c0663616c69676f301e170d3236313232333030303030305a170d3236313232
343031303030305a3011310f300d06035504030c0663616c69676f302a300506
032b6570032100d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af
021a68f707511a300506032b65700341007e0a4bc6a94c223ff5c360d341e579
b0201a36ead81dfcbc64879d9ac73233597c5c183fae0e6d330873433208f0bb
48f90fe2d36a75a3bf74c043a8c42f290d
```

SHA-256 of the 209 bytes: `65439753406178013dee09566c4df7b2c7098a0e6908dd00467c903546ab79f9`.

## Identity fingerprint

**Composite keys and signatures.** The identity keys of relays, authorities and studios, and the signing keys of relays, are `id-MLDSA65-Ed25519-SHA512` keys of RFC 10073:

| Object | Bytes | Layout |
|---|---|---|
| Public key | 1,984 | ML-DSA-65 public key 1,952, then Ed25519 public key 32 |
| Signature | 3,373 | ML-DSA-65 signature 3,309, then Ed25519 signature 64 |

- The message given to RFC 10073 is a label, then the fields. The label scheme is in `docs/spec/handshake.md`, section Labels. RFC 10073's own context (`ctx`) is always empty.
- A signature is valid only if both halves verify. The Ed25519 half uses strict verification (`verify_strict`). ML-DSA signing is hedged, as FIPS 204 recommends. A signer verifies each signature it made before it sends it.
- The scheme gives unforgeability of new messages, not of new signatures for a signed message. No Caligo protocol may use the bytes of a signature as an identifier or as a replay key.
- Plain Ed25519 signatures of other specs follow the same rule: label, then fields, strict verification.

**The fingerprint** of a composite identity key is 32 bytes:

```text
fingerprint = SHA3-256("caligo-identity-v1" | composite public key)
```

The input is 18 + 1,984 bytes. The function is the same for relays, authorities and studios. It names a relay in the consensus, in EXTEND and in the circuit handshake.

- Two identities are the same if and only if all 32 bytes are equal. No protocol uses a shortened fingerprint.
- A fingerprint is always computed from the key at hand. A fingerprint that a peer sends next to a key is compared, never trusted.

Check value: the public key `pk` of the test `id-MLDSA65-Ed25519-SHA512` in `vectors/external/rfc10073/testvectors.json` has the fingerprint `7a74d3ba93d801034de8fc1e20b4265e92aba76f43dc376befe854faace1287a`.

## Signing key certificate

A relay's identity key signs only certificates for its signing keys. The signing key, valid for at most 30 days, does the daily work, so that from M1a the identity key can be kept offline.

The certificate is 5,373 bytes. `docs/spec/wire.md` gives its layout: valid from, valid until, signing key, signature by the identity key. The signed message is 2,053 bytes:

```text
"caligo-signing-key-v1" | fingerprint 32 | valid from u64 | valid until u64 | signing key 1,984
```

where `fingerprint` is that of the identity key that signs.

**Checking one,** given the identity key and the fingerprint that the checker expects:

1. The fingerprint computed from the identity key equals the expected one.
2. valid from < valid until, and valid until − valid from is at most 2,592,000 (30 days).
3. The signature verifies under the identity key.
4. valid from ≤ now < valid until, with *now* of `docs/spec/dir.md`, section Time. There is no grace period. The [rotation](#rotation) rules leave room for clocks that are off by up to 3 hours.

**What the signing key signs:**

| Label | Object | Spec |
|---|---|---|
| `caligo-link-auth-v1` | LINK_AUTH | this file |
| `caligo-hubanswer-v1` | answers of a meeting relay to a player who has no link to it | `docs/spec/hub.md` |
| `caligo-descriptor-v1` | the relay's own descriptor (M1a) | `docs/spec/dir.md` |

It signs nothing else. A new use needs a new line here.

## LINK_AUTH

LINK_AUTH proves, once per connection, that the peer holds the identity it is listed under and that no one sits in the middle. Until it has verified, an endpoint has learned nothing about its peer.

### Link stream

The **link stream** carries LINK_AUTH, NETINFO and PADDING. It is the first bidirectional stream that the **responder** opens, QUIC stream id 1. The responder has to speak first, because an initiator may send nothing before it has checked the relay, and in QUIC only the opener of a stream can speak first on it.

- It stays open as long as the link. If either side finishes or resets it, the other closes the link with PROTOCOL.
- Every other bidirectional stream is one circuit and starts with CREATE. Links to a directory authority are the exception: there every other bidirectional stream is one exchange of `docs/spec/dir.md`.
- A client closes the link with PROTOCOL if the responder opens any other stream. Between relays both sides open circuit streams.

### Order

| Step | Responder | Initiator |
|---|---|---|
| 1 | When the TLS handshake is complete: opens the link stream, sends LINK_AUTH and NETINFO | Sends nothing |
| 2 | | Verifies the responder's LINK_AUTH |
| 3 | | A client sends NETINFO. A relay sends LINK_AUTH, then NETINFO |
| 4 | Reads the first message: LINK_AUTH means a relay, which it verifies; NETINFO means a client | May open circuit streams right after its NETINFO |

- **No payload before LINK_AUTH.** An initiator opens no stream and sends no application byte of any kind before step 2 has succeeded (`no_stream_before_link_auth`, `no_payload_before_auth`). QUIC and TLS handshake packets and ACKs are not application bytes.
- **Responder.** It neither reads nor acts on a circuit stream before it has a valid NETINFO, and on a relay link also a verified LINK_AUTH. Streams that come earlier wait within the limits above. It opens no circuit stream before that point.
- **NETINFO.** A client sends the constant of `docs/spec/wire.md`, so it gives away neither clock nor address. Each side sends one.
- **PADDING** is allowed for a side that has sent its own NETINFO and has read the other's.
- **A client never sends LINK_AUTH.** It presents no key and no name, and none is asked for.
- **Any other order** closes the link with PROTOCOL.
- **Time limit.** Each side closes the link with TIMEOUT if it has not finished its checks within 10 s, counted from the first Initial it sent (initiator) or accepted (responder).

### Signature

The message that the signing key signs is 156 bytes in both roles:

```text
"caligo-link-auth-v1" | role u8 | fingerprint 32 | peer 32 | exporter 32 | tls key 32 | timestamp u64
```

| Field | Value |
|---|---|
| role | 1 if the signer is the responder, 2 if it is the initiator |
| fingerprint | The signer's own identity fingerprint |
| peer | If the signer is the initiator: the identity fingerprint of the responder, whose LINK_AUTH it has verified by then. If the signer is the responder: 32 zero bytes, because it does not know yet who the initiator is |
| exporter | 32 bytes of the TLS 1.3 exporter (RFC 8446 section 7.5) of this connection, label `EXPORTER-caligo-link-v1`, context empty |
| tls key | The Ed25519 public key in the TLS certificate of this connection, bytes 103 to 134. It is the responder's key in both roles |
| timestamp | The signer's clock, as sent in the message |

Role, fingerprint, peer, exporter and tls key are not sent as such. The verifier fills in its own view of them: the role that the signer has, the fingerprint of the identity key received, as `peer` its own fingerprint if it is the responder and 32 zero bytes if it is the initiator, its own exporter value, and the certificate it saw or sent.

- **exporter** binds the signature to this connection. It depends on the key exchange and on every handshake message up to the server's Finished. A middleman has a different value on each side.
- **tls key** makes that binding explicit for the certificate.
- **role** stops reflection. Both ends share the exporter, so without it the responder's signature could be sent back to it as the initiator's.
- **fingerprint** ties the signature to one identity, even if one signing key were certified under two.
- **peer** names the relay that the initiator has accepted. A responder refuses an initiator that has accepted another relay on the same connection.

The exporter value is a secret of the connection. It is used for nothing else, never sent, never logged, and erased after the check.

### Checks

The verifier runs these in this order. All must pass, or it closes the link and uses nothing from it. A relay or an authority closes with the code given. A client closes with NONE, whichever check failed, and keeps the code given as the cause that it records for itself.

1. The message decodes by the rules of `docs/spec/wire.md`, which include that the timestamp lies inside the certificate's window. Otherwise PROTOCOL.
2. The fingerprint computed from the identity key is the expected one. Otherwise IDENTITY.
   - An initiator expects the fingerprint it wanted to reach, from the consensus or from the fallback list.
   - A relay as responder expects one that is listed in a consensus it currently accepts. An authority also expects those it admits by `docs/spec/dir.md`.
   - It is not the verifier's own fingerprint.
3. The signing key certificate passes [its checks](#signing-key-certificate). Otherwise IDENTITY.
4. The link signature verifies under the signing key in the certificate, over the message above. Otherwise IDENTITY.

**The clock.** The timestamp is not compared with the verifier's clock, and it does not make the signature fresh; the exporter does. If everything holds but step 4 of the certificate check, one of the two clocks is wrong or the relay runs on an expired key. The link closes all the same. To tell this case from others, a client runs check 4 also when only the time was wrong, and then reports "clock or relay certificate" with the timestamp, so that a user with a wrong clock learns the cause. It never adjusts its clock and never tells the relay the cause.

**After a failure** with the cause IDENTITY, a client counts the relay as unreachable. It never goes on without LINK_AUTH and has no setting to do so.

## Rotation

| Key | Lifetime | Replaced |
|---|---|---|
| TLS certificate key | 24 hours | Every 24 hours and at each start, with a new certificate. Never written to disk |
| Signing key | 30 days at most | At least 3 days before its certificate ends |
| Identity key | As long as the relay exists | Never. A new identity key is a new relay |
| Onion key | `docs/spec/handshake.md`, section Onion key rotation | |

- **TLS key.** New connections get the new certificate from the moment it exists. The old private key is erased when the last TLS handshake that uses it has ended, at the latest 10 s later.
- **Signing key.** A certificate's valid from is 3 hours before the moment it is made, its valid until is 30 days after valid from. A relay uses the new key at once and erases the old private key. Both margins together let a verifier be up to 3 hours off.
- **Open links** stay up through every rotation. LINK_AUTH is not repeated, and a link does not close because a certificate has ended since.
- **Loss of a key.** A stolen TLS key alone is worth nothing. A stolen signing key lets a thief pose as the relay until its certificate ends, or until the consensus drops the relay; there is no other revocation. A stolen identity key ends the identity.
- Under the test network root of day 1 the identity key may stay on the relay's disk, and the relay signs its own certificates. From M1a an operator can keep it offline and bring in certificates.

## Security properties

This section lists what the model of LINK_AUTH has to show. Nothing here is proved yet: `models/README.md` says for each model whether it is proved, unchecked or missing.

**Model.** The network belongs to the attacker. The TLS 1.3 handshake is modelled as an ephemeral key exchange, a transcript and an exporter value `e` derived from both; the responder signs the transcript with its TLS key `tk`. A client's expected fingerprint is authentic. Events, where `c` is a connection as one endpoint sees it:

| Event | When |
|---|---|
| `Sign(ID, role, peer, e, tk, ts)` | An honest relay `ID` signs a LINK_AUTH message. `peer` is `0`, the 32 zero bytes, if `role` is 1 |
| `AcceptResponder(c, ID, e, tk, ts)` | An initiator's checks of the responder's LINK_AUTH all pass |
| `AcceptInitiator(c, IDr, ID, e, tk, ts)` | The checks of responder `IDr` of an initiator's LINK_AUTH all pass |
| `AppSend(c)`, `CircuitRead(c)` | An endpoint sends an application byte, or a responder acts on a circuit stream |
| `RevealTLS(ID)`, `RevealSigning(ID)`, `RevealIdentity(ID)` | The attacker learns the TLS, signing or identity key |
| `Ed25519Broken`, `MLDSABroken`, `X25519Broken`, `MLKEMBroken` | From here on the attacker can forge with, or open, that primitive |

Three conditions limit what the attacker has done. The first two look at the trace before the accept event of the lemma, the third at the whole trace:

- **`ID` is clean:** neither `RevealSigning(ID)` nor `RevealIdentity(ID)` has happened before the accept.
- **Signatures hold:** `Ed25519Broken` and `MLDSABroken` have not both happened before the accept. One of them may have.
- **Key exchange holds:** `X25519Broken` and `MLKEMBroken` do not both happen anywhere in the trace, before or after the accept. One of them may. Recorded traffic can be opened later, so the time does not matter.

A lemma holds under exactly the conditions that its statement names. One that names none holds whatever is revealed or broken. The ephemeral keys of honest endpoints are never revealed in this model.

**Lemmas.** The names are the ones that `models/expected/link_auth.toml` lists.

| Lemma | Statement |
|---|---|
| `la_executable` | There is a trace with `AcceptResponder`, `AcceptInitiator` and `AppSend` on one relay link, and one with `AcceptResponder` and `AppSend` on a client link, with no reveal and nothing broken |
| `la_responder_authentication` | Injective agreement: if `ID` is clean and signatures hold, each `AcceptResponder(c, ID, e, tk, ts)` has its own earlier `Sign(ID, 1, 0, e, tk, ts)` with the same values |
| `la_initiator_authentication` | Injective agreement: if `ID` is clean and signatures hold, each `AcceptInitiator(c, IDr, ID, e, tk, ts)` has its own earlier `Sign(ID, 2, IDr, e, tk, ts)` with the same values |
| `la_mutual_agreement` | If `AcceptInitiator(c, IDr, ID, e, tk, ts)` happens, `ID` and `IDr` are clean and signatures hold, then `ID` had an earlier `AcceptResponder` for `IDr` with the same `e` and `tk` |
| `la_no_middleman` | If `AcceptResponder(c, ID, e, tk, ts)` happens, `ID` is clean, signatures hold and key exchange holds, then the attacker never knows `e` or the traffic keys of `c`, also when `RevealTLS(ID)` came first, and also when `ID` is revealed later |
| `la_no_reflection` | No endpoint accepts a LINK_AUTH that it signed itself. If `ID` is clean and signatures hold, no signature that `ID` made with one role is accepted for the other |
| `la_no_payload_before_auth` | Each `AppSend(c)` of an initiator comes after an `AcceptResponder` on `c`. Each `CircuitRead(c)` that a responder counts as coming from relay `ID` comes after an `AcceptInitiator` for `ID` on `c` |
| `la_exporter_unique` | Two different connections of honest endpoints that are not the two ends of one connection never have the same `e` |
| `la_label_separation` | If `ID` is clean and signatures hold, no signature that the signing key of `ID` made for another label is accepted as a LINK_AUTH, and no LINK_AUTH signature of `ID` is accepted for another label |
| `la_hybrid_authentication` | `la_responder_authentication` and `la_no_middleman` hold in two cases. Classical half broken: `Ed25519Broken` and `X25519Broken` happen at the start, `MLDSABroken` does not happen before the accept, and `MLKEMBroken` never happens. Post-quantum half broken: `MLDSABroken` and `MLKEMBroken` happen at the start, `Ed25519Broken` does not happen before the accept, and `X25519Broken` never happens. `ID` is clean in both |

`la_no_middleman` is the reason for signing on every connection: a stolen 24-hour TLS key is useless, and an attacker who breaks elliptic curves during the handshake still cannot pose as a guard.

`la_mutual_agreement` does not need the key exchange, because the initiator's signature names the responder. Without the field `peer`, and with both halves of the key exchange broken, a dishonest relay that the initiator wanted to reach could pass the connection on to `IDr` and replace the LINK_AUTH of `IDr` by its own over the same `e` and `tk`. `IDr` would then accept an initiator that had accepted another relay. With the field, the signature names that other relay, and check 4 of `IDr` fails.

**Not claimed.**

- Once both halves of the signature are broken, nothing is claimed about who the peer is. Once both halves of the key exchange are broken, nothing is claimed about secrecy.
- LINK_AUTH does not hide that a host is a Caligo relay. Anyone who connects receives its identity.
- It proves which relay the peer is, not that the relay is honest.
- A client does not say why it refused a LINK_AUTH, but the relay sees whether it accepted. A dishonest relay chooses the window of its own certificate, so on each link it can learn whether the client's clock lies inside that window.
- The first flight looks the same for every Caligo client. It does not look like a browser's.
- That clients send no identity follows from the message formats. It is a check on code (`wire_image_v1`, `docs/spec/wire.md` section No client clock), not a lemma.
