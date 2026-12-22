# Dependencies

| Crate | Version | Reason |
|---|---|---|
| libcrux-ml-kem | 0.0.13 | ML-KEM-768 key exchange |
| libcrux-ml-dsa | 0.0.13 | ML-DSA-65 signatures |
| libcrux-sha3 | 0.0.13 | SHA-3 and SHAKE |
| curve25519-dalek | 5.1.0 | X25519 and curve arithmetic |
| ed25519-dalek | 3.0.0 | Ed25519 signatures |
| aes | 0.9.4 | AES block cipher |
| aes-gcm | 0.11.1 | AES-GCM AEAD |
| chacha20poly1305 | 0.11.0 | ChaCha20-Poly1305 AEAD |
| polyval | 0.7.3 | POLYVAL universal hash |
| hkdf | 0.13.0 | HKDF key derivation |
| hmac | 0.13.0 | HMAC |
| sha2 | 0.11.3 | SHA-2 hashes |
| getrandom | 0.4.4 | Operating system randomness |
| rand_core | 0.10.1 | Random generator traits the primitive crates take |
| zeroize | 1.9.2 | Wiping secrets from memory |
| subtle | 2.6.1 | Constant-time comparison |
| bytes | 1.12.2 | BytesMut taken by quinn-proto PacketKey::decrypt |
| rustls | 0.23.49 | TLS 1.3 state machine, with our own provider |
| quinn-proto | 0.11.19 | QUIC state machine |
| quinn-udp | 0.6.3 | UDP socket I/O for QUIC |
| rustix | 1.1.6 | Safe poll, socket, process and clock calls on Unix |
| tracing | 0.1.45 | Structured logging |
| tracing-subscriber | 0.3.24 | Log subscriber base for the scrubber |
| serde | 1.0.230 | Serialisation derives for configuration and tools |
| toml | 1.2.3 | Topology and tool configuration files |
| cbindgen | 0.29.4 | Generates caligo.h |
| csbindgen | 1.9.8 | Generates the C# bindings |
| proptest | 1.12.0 | Property tests, tests only |
| serde_json | 1.0.157 | Test vector loading and xtask JSON |
| clatter | 2.3.0 | IK handshake test oracle, tests only |
| loom | 0.7.3 | Concurrency model checking, tests only |
| libfuzzer-sys | 0.4.13 | Fuzz harness runtime, fuzz workspace only |

## Crate graph

The direct dependencies that each crate of both workspaces may declare. The graph is frozen: `scripts/xc xtask deps-check` fails when a manifest and this table differ, so a new edge needs a change of the plan and of this table in one reviewed commit. No crate has a build dependency. Only `caligo-crypto` names primitive crates.

| Crate | Normal dependencies | Development dependencies |
|---|---|---|
| caligo-crypto | libcrux-ml-kem, libcrux-ml-dsa, libcrux-sha3, curve25519-dalek, ed25519-dalek, aes, aes-gcm, chacha20poly1305, polyval, hkdf, hmac, sha2, getrandom, rand_core, zeroize, subtle | proptest, serde_json |
| caligo-wire | caligo-crypto | proptest, serde_json |
| caligo-tls | caligo-crypto, caligo-wire, bytes, rustls, quinn-proto | proptest, serde_json |
| caligo-io | caligo-tls, quinn-proto, quinn-udp, rustix | proptest |
| caligo-proto | caligo-crypto, caligo-wire | proptest, serde_json |
| caligo-netdoc | caligo-crypto, caligo-wire | proptest |
| caligo-client | caligo-proto, caligo-netdoc, caligo-io, caligo-tls | proptest |
| caligo-game | caligo-client, caligo-crypto | proptest, serde_json, clatter |
| caligo-ffi | caligo-client, caligo-game | loom |
| caligo-trace | tracing, tracing-subscriber | none |
| caligo-relay | caligo-proto, caligo-netdoc, caligo-io, caligo-tls, caligo-game, caligo-trace | proptest |
| caligo-dirauth | caligo-netdoc, caligo-io, caligo-tls, caligo-trace | none |
| caligo-daemon | caligo-client, caligo-trace | proptest |
| caligo-admit | caligo-game, caligo-client, caligo-trace | none |
| caligo-sim | caligo-netdoc, serde, toml | none |
| caligo-perf | caligo-client, caligo-game | none |
| xtask | serde, serde_json, toml, cbindgen, csbindgen, caligo-netdoc, caligo-crypto | none |
| caligo-fuzz | libfuzzer-sys, caligo-wire, caligo-proto, caligo-netdoc, caligo-daemon, caligo-tls, caligo-io, caligo-game, caligo-ffi | none |

## Locked crates

Both lock files together, with each version's publication date from the crates.io index, read 2026-12-22. Every version was at least 7 days old and not yanked. `Locked` is the day the version went into a lock file and `Yanked` is what the index said that day; whoever changes a lock file looks both up again. `scripts/xc xtask deps-check` reads this table.

| Crate | Version | Published | Locked | Yanked |
|---|---|---|---|---|
| aead | 0.5.2 | 2023-04-02 | 2026-12-22 | no |
| aead | 0.6.1 | 2026-06-17 | 2026-12-22 | no |
| aes | 0.8.4 | 2024-02-13 | 2026-12-22 | no |
| aes | 0.9.4 | 2026-11-02 | 2026-12-22 | no |
| aes-gcm | 0.10.3 | 2023-09-21 | 2026-12-22 | no |
| aes-gcm | 0.11.1 | 2026-08-21 | 2026-12-22 | no |
| aho-corasick | 1.1.5 | 2026-08-03 | 2026-12-22 | no |
| arbitrary | 1.5.0 | 2026-10-06 | 2026-12-22 | no |
| arrayvec | 0.7.9 | 2026-11-28 | 2026-12-22 | no |
| autocfg | 1.5.2 | 2026-12-14 | 2026-12-22 | no |
| bindgen | 0.73.2 | 2026-09-08 | 2026-12-22 | no |
| bitflags | 2.13.2 | 2026-09-10 | 2026-12-22 | no |
| blake2 | 0.10.6 | 2022-12-16 | 2026-12-22 | no |
| block-buffer | 0.10.4 | 2023-03-09 | 2026-12-22 | no |
| block-buffer | 0.12.2 | 2026-12-07 | 2026-12-22 | no |
| bumpalo | 3.20.4 | 2026-11-13 | 2026-12-22 | no |
| bytes | 1.12.2 | 2026-11-17 | 2026-12-22 | no |
| cbindgen | 0.29.4 | 2026-06-09 | 2026-12-22 | no |
| cc | 1.14.0 | 2026-12-11 | 2026-12-22 | no |
| cexpr | 0.6.0 | 2021-10-11 | 2026-12-22 | no |
| cfg-if | 1.0.5 | 2026-09-16 | 2026-12-22 | no |
| cfg_aliases | 0.2.2 | 2026-07-16 | 2026-12-22 | no |
| chacha20 | 0.9.1 | 2023-04-01 | 2026-12-22 | no |
| chacha20 | 0.10.2 | 2026-08-27 | 2026-12-22 | no |
| chacha20poly1305 | 0.10.1 | 2022-08-10 | 2026-12-22 | no |
| chacha20poly1305 | 0.11.0 | 2026-06-28 | 2026-12-22 | no |
| cipher | 0.4.4 | 2023-03-09 | 2026-12-22 | no |
| cipher | 0.5.2 | 2026-05-19 | 2026-12-22 | no |
| clang-sys | 1.9.1 | 2026-07-29 | 2026-12-22 | no |
| clatter | 2.3.0 | 2026-08-30 | 2026-12-22 | no |
| cmov | 0.5.4 | 2026-05-28 | 2026-12-22 | no |
| core-models | 0.0.7 | 2026-07-15 | 2026-12-22 | no |
| core_detect | 1.0.0 | 2021-05-09 | 2026-12-22 | no |
| cpubits | 0.1.1 | 2026-04-28 | 2026-12-22 | no |
| cpufeatures | 0.2.17 | 2025-01-25 | 2026-12-22 | no |
| cpufeatures | 0.3.2 | 2026-12-09 | 2026-12-22 | no |
| crabgrind | 0.4.0 | 2026-10-01 | 2026-12-22 | no |
| crypto-common | 0.1.7 | 2025-11-12 | 2026-12-22 | no |
| crypto-common | 0.2.2 | 2026-05-19 | 2026-12-22 | no |
| csbindgen | 1.9.8 | 2026-05-20 | 2026-12-22 | no |
| ctr | 0.9.2 | 2022-09-30 | 2026-12-22 | no |
| ctr | 0.10.1 | 2026-05-20 | 2026-12-22 | no |
| ctutils | 0.4.9 | 2026-12-06 | 2026-12-22 | no |
| curve25519-dalek | 4.1.3 | 2024-06-18 | 2026-12-22 | no |
| curve25519-dalek | 5.1.0 | 2026-11-29 | 2026-12-22 | no |
| curve25519-dalek-derive | 0.1.1 | 2023-10-31 | 2026-12-22 | no |
| digest | 0.10.7 | 2023-05-19 | 2026-12-22 | no |
| digest | 0.11.3 | 2026-05-03 | 2026-12-22 | no |
| displaydoc | 0.2.7 | 2026-07-28 | 2026-12-22 | no |
| ed25519 | 3.0.0 | 2026-05-03 | 2026-12-22 | no |
| ed25519-dalek | 3.0.0 | 2026-07-06 | 2026-12-22 | no |
| equivalent | 1.0.3 | 2026-10-13 | 2026-12-22 | no |
| errno | 0.3.15 | 2026-11-12 | 2026-12-22 | no |
| fastrand | 2.5.0 | 2026-07-19 | 2026-12-22 | no |
| fiat-crypto | 0.2.9 | 2024-05-12 | 2026-12-22 | no |
| fiat-crypto | 0.3.0 | 2025-06-04 | 2026-12-22 | no |
| find-msvc-tools | 0.1.18 | 2026-12-11 | 2026-12-22 | no |
| futures-core | 0.3.34 | 2026-08-11 | 2026-12-22 | no |
| futures-task | 0.3.34 | 2026-08-11 | 2026-12-22 | no |
| futures-util | 0.3.34 | 2026-08-11 | 2026-12-22 | no |
| generator | 0.8.15 | 2026-12-15 | 2026-12-22 | no |
| generic-array | 0.14.7 | 2023-03-28 | 2026-12-22 | no |
| getrandom | 0.2.17 | 2026-01-11 | 2026-12-22 | no |
| getrandom | 0.3.4 | 2025-10-14 | 2026-12-22 | no |
| getrandom | 0.4.4 | 2026-12-07 | 2026-12-22 | no |
| ghash | 0.5.1 | 2024-03-03 | 2026-12-22 | no |
| ghash | 0.6.0 | 2026-02-28 | 2026-12-22 | no |
| glob | 0.3.4 | 2026-07-21 | 2026-12-22 | no |
| hashbrown | 0.17.2 | 2026-11-22 | 2026-12-22 | no |
| hax-lib | 0.3.7 | 2026-05-20 | 2026-12-22 | no |
| hax-lib | 0.4.2 | 2026-10-01 | 2026-12-22 | no |
| hax-lib-macros | 0.3.7 | 2026-05-20 | 2026-12-22 | no |
| hax-lib-macros | 0.4.2 | 2026-10-01 | 2026-12-22 | no |
| hax-lib-macros-types | 0.3.7 | 2026-05-20 | 2026-12-22 | no |
| hax-lib-macros-types | 0.4.2 | 2026-10-01 | 2026-12-22 | no |
| heck | 0.5.0 | 2024-03-12 | 2026-12-22 | no |
| hkdf | 0.13.0 | 2026-03-30 | 2026-12-22 | no |
| hmac | 0.13.0 | 2026-03-29 | 2026-12-22 | no |
| hybrid-array | 0.2.3 | 2024-12-07 | 2026-12-22 | no |
| hybrid-array | 0.4.16 | 2026-12-09 | 2026-12-22 | no |
| indexmap | 2.15.0 | 2026-12-12 | 2026-12-22 | no |
| inout | 0.1.4 | 2025-02-21 | 2026-12-22 | no |
| inout | 0.2.6 | 2026-11-07 | 2026-12-22 | no |
| itoa | 1.0.19 | 2026-11-09 | 2026-12-22 | no |
| jobserver | 0.1.35 | 2026-07-06 | 2026-12-22 | no |
| js-sys | 0.3.107 | 2026-10-30 | 2026-12-22 | no |
| keccak | 0.1.6 | 2026-02-13 | 2026-12-22 | no |
| kem | 0.3.0-pre.0 | 2024-04-17 | 2026-12-22 | no |
| lazy_static | 1.5.1 | 2026-10-01 | 2026-12-22 | no |
| libc | 0.2.191 | 2026-10-16 | 2026-12-22 | no |
| libcrux-intrinsics | 0.0.11 | 2026-12-09 | 2026-12-22 | no |
| libcrux-macros | 0.0.5 | 2026-12-09 | 2026-12-22 | no |
| libcrux-ml-dsa | 0.0.13 | 2026-12-09 | 2026-12-22 | no |
| libcrux-ml-kem | 0.0.13 | 2026-12-09 | 2026-12-22 | no |
| libcrux-platform | 0.0.5 | 2026-12-09 | 2026-12-22 | no |
| libcrux-secrets | 0.0.9 | 2026-12-09 | 2026-12-22 | no |
| libcrux-sha3 | 0.0.13 | 2026-12-09 | 2026-12-22 | no |
| libcrux-traits | 0.0.11 | 2026-12-09 | 2026-12-22 | no |
| libfuzzer-sys | 0.4.13 | 2026-06-04 | 2026-12-22 | no |
| libloading | 0.8.9 | 2025-09-21 | 2026-12-22 | no |
| linux-raw-sys | 0.12.1 | 2025-12-23 | 2026-12-22 | no |
| log | 0.4.35 | 2026-10-30 | 2026-12-22 | no |
| loom | 0.7.3 | 2026-11-08 | 2026-12-22 | no |
| lru-slab | 0.1.3 | 2026-09-13 | 2026-12-22 | no |
| matchers | 0.2.0 | 2024-07-01 | 2026-12-22 | no |
| memchr | 2.8.4 | 2026-12-06 | 2026-12-22 | no |
| minimal-lexical | 0.2.1 | 2021-10-04 | 2026-12-22 | no |
| ml-kem | 0.2.3 | 2026-02-17 | 2026-12-22 | no |
| nom | 7.1.3 | 2023-01-15 | 2026-12-22 | no |
| nu-ansi-term | 0.50.3 | 2025-10-10 | 2026-12-22 | no |
| num-bigint | 0.4.8 | 2026-07-05 | 2026-12-22 | no |
| num-integer | 0.1.47 | 2026-08-12 | 2026-12-22 | no |
| num-traits | 0.2.19 | 2024-05-03 | 2026-12-22 | no |
| once_cell | 1.21.4 | 2026-03-12 | 2026-12-22 | no |
| opaque-debug | 0.3.1 | 2024-03-01 | 2026-12-22 | no |
| pastey | 0.2.3 | 2026-05-20 | 2026-12-22 | no |
| pin-project-lite | 0.2.19 | 2026-12-02 | 2026-12-22 | no |
| pkg-config | 0.3.34 | 2026-08-14 | 2026-12-22 | no |
| poly1305 | 0.8.0 | 2022-07-31 | 2026-12-22 | no |
| poly1305 | 0.9.1 | 2026-07-08 | 2026-12-22 | no |
| polyval | 0.6.2 | 2024-03-03 | 2026-12-22 | no |
| polyval | 0.7.3 | 2026-07-17 | 2026-12-22 | no |
| prettyplease | 0.3.0 | 2026-07-18 | 2026-12-22 | no |
| proc-macro-error-attr2 | 2.0.0 | 2024-09-05 | 2026-12-22 | no |
| proc-macro-error2 | 2.0.1 | 2024-09-06 | 2026-12-22 | no |
| proc-macro2 | 1.0.107 | 2026-07-19 | 2026-12-22 | no |
| proptest | 1.12.0 | 2026-10-10 | 2026-12-22 | no |
| quinn-proto | 0.11.19 | 2026-09-30 | 2026-12-22 | no |
| quinn-udp | 0.6.3 | 2026-09-30 | 2026-12-22 | no |
| quote | 1.0.47 | 2026-07-19 | 2026-12-22 | no |
| r-efi | 5.3.0 | 2025-06-17 | 2026-12-22 | no |
| r-efi | 7.2.0 | 2026-11-13 | 2026-12-22 | no |
| rand | 0.10.5 | 2026-12-09 | 2026-12-22 | no |
| rand_core | 0.6.4 | 2022-09-15 | 2026-12-22 | no |
| rand_core | 0.10.1 | 2026-04-13 | 2026-12-22 | no |
| rand_pcg | 0.10.3 | 2026-11-18 | 2026-12-22 | no |
| rand_xorshift | 0.5.0 | 2026-02-02 | 2026-12-22 | no |
| regex | 1.13.2 | 2026-11-18 | 2026-12-22 | no |
| regex-automata | 0.4.19 | 2026-11-18 | 2026-12-22 | no |
| regex-syntax | 0.8.12 | 2026-11-18 | 2026-12-22 | no |
| ring | 0.17.14 | 2025-03-11 | 2026-12-22 | no |
| rustc-hash | 2.1.5 | 2026-12-15 | 2026-12-22 | no |
| rustc_version | 0.4.1 | 2024-08-28 | 2026-12-22 | no |
| rustix | 1.1.6 | 2026-10-27 | 2026-12-22 | no |
| rustls | 0.23.49 | 2026-12-11 | 2026-12-22 | no |
| rustls-pki-types | 1.16.0 | 2026-11-10 | 2026-12-22 | no |
| rustls-webpki | 0.103.17 | 2026-11-12 | 2026-12-22 | no |
| rustversion | 1.0.23 | 2026-07-07 | 2026-12-22 | no |
| scoped-tls | 1.0.1 | 2022-10-31 | 2026-12-22 | no |
| semver | 1.0.28 | 2026-04-04 | 2026-12-22 | no |
| serde | 1.0.230 | 2026-12-08 | 2026-12-22 | no |
| serde_core | 1.0.230 | 2026-12-08 | 2026-12-22 | no |
| serde_derive | 1.0.230 | 2026-12-08 | 2026-12-22 | no |
| serde_json | 1.0.157 | 2026-12-07 | 2026-12-22 | no |
| serde_spanned | 1.1.3 | 2026-11-06 | 2026-12-22 | no |
| sha2 | 0.10.9 | 2025-04-30 | 2026-12-22 | no |
| sha2 | 0.11.3 | 2026-11-30 | 2026-12-22 | no |
| sha3 | 0.10.9 | 2026-04-19 | 2026-12-22 | no |
| sharded-slab | 0.1.7 | 2023-10-04 | 2026-12-22 | no |
| shlex | 2.0.1 | 2026-05-17 | 2026-12-22 | no |
| signature | 3.0.0 | 2026-05-02 | 2026-12-22 | no |
| slab | 0.4.12 | 2026-01-31 | 2026-12-22 | no |
| smallvec | 1.16.6 | 2026-11-18 | 2026-12-22 | no |
| socket2 | 0.6.7 | 2026-12-11 | 2026-12-22 | no |
| subtle | 2.6.1 | 2024-06-24 | 2026-12-22 | no |
| syn | 1.0.109 | 2023-02-24 | 2026-12-22 | no |
| syn | 2.0.119 | 2026-07-15 | 2026-12-22 | no |
| syn | 3.0.10 | 2026-11-09 | 2026-12-22 | no |
| tempfile | 3.27.0 | 2026-03-11 | 2026-12-22 | no |
| thiserror | 2.0.21 | 2026-09-23 | 2026-12-22 | no |
| thiserror-impl | 2.0.21 | 2026-09-23 | 2026-12-22 | no |
| thiserror-impl-no-std | 2.0.2 | 2022-05-27 | 2026-12-22 | no |
| thiserror-no-std | 2.0.2 | 2022-05-27 | 2026-12-22 | no |
| thread_local | 1.1.10 | 2026-07-10 | 2026-12-22 | no |
| tinyvec | 1.13.3 | 2026-09-13 | 2026-12-22 | no |
| toml | 0.9.12+spec-1.1.0 | 2026-02-10 | 2026-12-22 | no |
| toml | 1.2.3+spec-1.1.0 | 2026-11-25 | 2026-12-22 | no |
| toml_datetime | 0.7.5+spec-1.1.0 | 2025-12-18 | 2026-12-22 | no |
| toml_datetime | 1.1.3+spec-1.1.0 | 2026-11-06 | 2026-12-22 | no |
| toml_parser | 1.1.7+spec-1.1.0 | 2026-11-25 | 2026-12-22 | no |
| toml_writer | 1.2.0+spec-1.1.0 | 2026-11-04 | 2026-12-22 | no |
| tracing | 0.1.45 | 2026-12-14 | 2026-12-22 | no |
| tracing-core | 0.1.37 | 2026-12-11 | 2026-12-22 | no |
| tracing-log | 0.2.0 | 2023-10-25 | 2026-12-22 | no |
| tracing-subscriber | 0.3.24 | 2026-12-14 | 2026-12-22 | no |
| typenum | 1.20.1 | 2026-05-29 | 2026-12-22 | no |
| unarray | 0.1.4 | 2022-11-30 | 2026-12-22 | no |
| unicode-ident | 1.0.27 | 2026-10-12 | 2026-12-22 | no |
| universal-hash | 0.5.1 | 2023-05-19 | 2026-12-22 | no |
| universal-hash | 0.6.1 | 2026-02-27 | 2026-12-22 | no |
| untrusted | 0.9.0 | 2021-07-13 | 2026-12-22 | no |
| uuid | 1.29.3 | 2026-11-17 | 2026-12-22 | no |
| valuable | 0.1.1 | 2025-01-17 | 2026-12-22 | no |
| version_check | 0.9.5 | 2024-07-25 | 2026-12-22 | no |
| wasi | 0.11.1+wasi-snapshot-preview1 | 2025-06-10 | 2026-12-22 | no |
| wasip2 | 1.0.4+wasi-0.2.12 | 2026-06-12 | 2026-12-22 | no |
| wasm-bindgen | 0.2.130 | 2026-10-30 | 2026-12-22 | no |
| wasm-bindgen-macro | 0.2.130 | 2026-10-30 | 2026-12-22 | no |
| wasm-bindgen-macro-support | 0.2.130 | 2026-10-30 | 2026-12-22 | no |
| wasm-bindgen-shared | 0.2.130 | 2026-10-30 | 2026-12-22 | no |
| web-time | 1.1.0 | 2024-03-01 | 2026-12-22 | no |
| windows-link | 0.2.1 | 2025-10-06 | 2026-12-22 | no |
| windows-link | 0.101.0 | 2026-11-30 | 2026-12-22 | no |
| windows-sys | 0.52.0 | 2023-11-15 | 2026-12-22 | no |
| windows-sys | 0.61.2 | 2025-10-06 | 2026-12-22 | no |
| windows-targets | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| windows_aarch64_gnullvm | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| windows_aarch64_msvc | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| windows_i686_gnu | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| windows_i686_gnullvm | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| windows_i686_msvc | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| windows_x86_64_gnu | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| windows_x86_64_gnullvm | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| windows_x86_64_msvc | 0.52.6 | 2024-07-03 | 2026-12-22 | no |
| winnow | 0.7.15 | 2026-03-05 | 2026-12-22 | no |
| winnow | 1.0.5 | 2026-11-05 | 2026-12-22 | no |
| wit-bindgen | 0.57.1 | 2026-04-17 | 2026-12-22 | no |
| x25519-dalek | 2.0.1 | 2024-02-07 | 2026-12-22 | no |
| zeroize | 1.9.2 | 2026-11-17 | 2026-12-22 | no |
| zeroize_derive | 1.5.0 | 2026-06-12 | 2026-12-22 | no |
| zmij | 1.0.23 | 2026-07-13 | 2026-12-22 | no |

## Hazmat features

Crates that are built with a feature named `hazmat`. None of our manifests may ask for one; a row says which crate does and why that is acceptable.

| Crate | Version | Enabled by | Reason |
|---|---|---|---|
| polyval | 0.7.3 | ghash 0.6.0 | ghash, which aes-gcm uses for its tag, needs the raw POLYVAL field type; Caligo never calls that interface |

## Policy exceptions

Every entry of `[licenses].exceptions` and `[advisories].ignore` in `deny.toml` has one row. `deps-check` fails on the day after the expiry date. `never` is allowed for the licence of our own crates only.

| Kind | Subject | Expires | Reason |
|---|---|---|---|
| advisory | RUSTSEC-2026-0620 | 2027-03-31 | It concerns the AVX-512 backend of curve25519-dalek before 5.1.0. Version 4.1.3 is locked only through clatter, a test oracle that never ships |
| licence | cbindgen@0.29.4 | 2027-06-30 | MPL-2.0 build tool that writes caligo.h; no product links it |
| licence | libfuzzer-sys | 2027-06-30 | NCSA fuzzing runtime, fuzz workspace only |
| licence | caligo-admit | never | Our own GPL-3.0-or-later crate |
| licence | caligo-daemon | never | Our own GPL-3.0-or-later crate |
| licence | caligo-dirauth | never | Our own GPL-3.0-or-later crate |
| licence | caligo-perf | never | Our own GPL-3.0-or-later crate |
| licence | caligo-relay | never | Our own GPL-3.0-or-later crate |
| licence | caligo-sim | never | Our own GPL-3.0-or-later crate |
| licence | caligo-trace | never | Our own GPL-3.0-or-later crate |
| licence | caligo-fuzz | never | Our own GPL-3.0-or-later crate |
| licence | xtask | never | Our own GPL-3.0-or-later crate |

## Toolchain components

Rust 1.100.1, SHA-256 of each `.tar.xz` from the signed channel manifest `channel-rust-1.100.1.toml`.

| Component | Target | SHA-256 |
|---|---|---|
| cargo | x86_64-unknown-linux-gnu | f0a81f7ea2e3238e85fadb3b9f5bc03111ed368697a04dd350567f6ed836d638 |
| rustc | x86_64-unknown-linux-gnu | e8e8f0a79da23a7526aea34f2da59e96ea8f51e4ef5e5a3831f71f41e63a495e |
| clippy-preview | x86_64-unknown-linux-gnu | b52b5e99cefde12a46f861c39f335a4fc441e5c56bddf1f4884536ebf29a6fd7 |
| rustfmt-preview | x86_64-unknown-linux-gnu | 26c96dbf9253c9be9c340233d91ca9e385095335fd8a97a2698373e188620461 |
| llvm-tools-preview | x86_64-unknown-linux-gnu | 0b5daa0ac9606041741552495a5bd8824623afe723a05d7f5deb657264c696bd |
| rust-std | x86_64-unknown-linux-gnu | 27c6ff8ce7d6a968dc98c74e0c214a92a1e7b61d7c2b027189040bc649a4bdc1 |
| rust-std | aarch64-linux-android | d9daf1a486f35c2fa586ec6404c523bdbb45fc5de4bb491a7e5f8c0f6b798e64 |
| rust-std | x86_64-unknown-linux-musl | 077a34ee391534782ff4b33e7d47f9517f694b92ae7c60e2a8526cce043da8ad |
| rust-std | aarch64-unknown-linux-musl | af15016b12ee0e63c54c6142c4dd141a6cdbd98cba2ccecbc1e1ab22eadc7353 |

## Build tools

cargo-nextest 0.9.154, cargo-vet 0.10.5, cargo-audit 0.23.0, cargo-mutants 27.1.0, cargo-deny 0.22.3, cargo-about 0.9.3, ast-grep 0.51.4, cargo-fuzz 0.13.2 (built with nightly-2026-12-15), Miri from nightly-2026-12-15. Proof tools: Tamarin 1.12.0, Maude 3.5.1, OCaml 4.14.5, ProVerif 2.05, CryptoVerif 2.13.
