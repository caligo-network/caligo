# External test vectors

Fetched 2026-12-23 (P0-S10). All files are unmodified upstream bytes, used as data only: never build, import or execute them. Check with:

    grep -E '^[0-9a-f]{64}  ' SOURCES.md | sha256sum --quiet -c -

## ML-KEM

- Source: https://github.com/usnistgov/ACVP-Server/tree/3adf0837732eab0f801b387692b2db2166687208/gen-val/json-files
- Licence: NIST public-service software notice, section "License" of acvp/README.md (listed here, covers ML-DSA too).
- prompt.json and expectedResults.json only. Each file holds all parameter sets; use ML-KEM-768.
- Left out: internalProjection, registration, validation files and the `-tr1` directories.

```
47709884b4d8b462f5fa7de8b5f88a06b9a774e223c55f32c004351c65fcf122  acvp/ML-KEM-encapDecap-FIPS203/expectedResults.json
ace9bd00814c71c9b1043438533c28c81f57b880d795ff1ab0d0b5a5edc2f29d  acvp/ML-KEM-encapDecap-FIPS203/prompt.json
f88e02c023e01202529f4701fcfd81426ba6a074c0d2a64df044fbadf01e170f  acvp/ML-KEM-keyGen-FIPS203/expectedResults.json
41fba17a98bd1f1964b0aadc5ea0c719a25c2a147a953a8671e55a5008363fec  acvp/ML-KEM-keyGen-FIPS203/prompt.json
46e2f346d7ba4755427bd34dac35b091567ebc6778838ab839565d5724525e39  acvp/README.md
```

## ML-DSA

- Source: same repository and commit as ML-KEM.
- Licence: acvp/README.md.
- Same selection rule as ML-KEM; use ML-DSA-65. sigGen is the FIPS204 directory, not `-tr1`.

```
2de20e48f07d0e3895b84197917f564504670f17c368a36eae1eed4bc20dbf85  acvp/ML-DSA-keyGen-FIPS204/expectedResults.json
e452891e6849605ece0dedaf0d4cd216cda283abd950d7503921e7b46a3f7953  acvp/ML-DSA-keyGen-FIPS204/prompt.json
17bf0355c6e30c58bf2947d01c1018c0290cb675faf1801a480ab2887e435261  acvp/ML-DSA-sigGen-FIPS204/expectedResults.json
ac916a58f4db15d30684686deaec4426b8d713932f0389ff2728e93abd7f62d6  acvp/ML-DSA-sigGen-FIPS204/prompt.json
09404115e6ae01df4d7da39d26923f5e7d0f4f4aa8337968e06151ec322e4013  acvp/ML-DSA-sigVer-FIPS204/expectedResults.json
c079f98addbde09bb8a577fa37683fa592a32e82ea116f1de21c91eda8c8c9bb  acvp/ML-DSA-sigVer-FIPS204/prompt.json
```

## CGO

- Source: https://gitlab.torproject.org/tpo/core/arti/-/tree/02a2bccb71457d19ddcc9c973badcac5598fd492/crates/tor-proto
- Licence: MIT OR Apache-2.0 (crates/tor-proto/Cargo.toml); texts in arti/LICENSE-MIT and arti/LICENSE-APACHE.
- Whole Rust source files, used as data only.
- Vectors are in testdata/cgo_*.rs; cgo.rs is the file that includes them.

```
cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30  arti/LICENSE-APACHE
e40081d18f17b6783fcb554ae42f6fa3548988e4d705a3e4541e2ef240293040  arti/LICENSE-MIT
914e045a8a0756a17151fb59332d4db942a74aa986e9fade3c55009d80fde9b4  arti/crates/tor-proto/src/crypto/cell/cgo.rs
0747e85122c2ee3e5c7b37e963eb35556dd45340869df7a0b0cd87a66d006ffb  arti/crates/tor-proto/testdata/cgo_client.rs
45a4e7d44b262efe19f715a150da44a43f707b9602b810302633197868738fb5  arti/crates/tor-proto/testdata/cgo_et.rs
71c35292450b26fd3d584216fabff65fd6d686f3f946dbcce4f948c2fad69fa6  arti/crates/tor-proto/testdata/cgo_prf.rs
e4e152cd5e443046d59d95b38f345ec2f4ee8d42aeab466b4e5af5c508920343  arti/crates/tor-proto/testdata/cgo_relay.rs
fc5de344ce95e47e3ac46287038f791b11cb878c6cabdcb149626db5a89eee30  arti/crates/tor-proto/testdata/cgo_uiv.rs
```

## ntor

- Source: https://gitlab.torproject.org/tpo/core/arti/-/tree/02a2bccb71457d19ddcc9c973badcac5598fd492/crates/tor-proto
- Licence: MIT OR Apache-2.0 (crates/tor-proto/Cargo.toml); texts in arti/LICENSE-MIT and arti/LICENSE-APACHE.
- Whole Rust source files, used as data only.
- Vectors are inline in the `test` module (`test_ntor3_testvec`).

```
66596b1e6afa60dd61adb4a917dd6ac94ec8c0a040fe08cf39b561189b5deda6  arti/crates/tor-proto/src/crypto/handshake/ntor_v3.rs
```

## 8452

- Source: https://www.rfc-editor.org/rfc/rfc8452.txt (RFC, immutable; no commit).
- Licence: IETF Trust Legal Provisions, notice inside the file.
- POLYVAL: section 3 and Appendix A.

```
ca48ec466b401ce5d68d6d1628127a1800adcc16f2573646aaa3d7df284d3c17  rfc/rfc8452.txt
```

## 9001

- Source: https://www.rfc-editor.org/rfc/rfc9001.txt (RFC, immutable; no commit).
- Licence: IETF Trust Legal Provisions, notice inside the file.
- Use Appendix A.

```
3bbaecdf5afd278052a2c48348ce118c4ff8d0cf6b9915549858171b3f98a591  rfc/rfc9001.txt
```

## 10073

- Source: https://github.com/lamps-wg/draft-composite-sigs/tree/f0627ab34acfe1aee0abce4bee91ed2b577eab76/src (repository and commit named by reference [TestVectors] of RFC 10073).
- Licence: rfc10073/license.txt.
- Holds all algorithms; use id-MLDSA65-Ed25519-SHA512. At fetch time every string value matched Appendix E of https://www.rfc-editor.org/rfc/rfc10073.txt (RFC text not stored).

```
df6e10567fa902dfe43d23fcfbb3ff2d1e9a01c2aca8f8cdc26b4f2773e92c2c  rfc10073/license.txt
a60f697f9fd94c3cd5e4501a40c4396d9a9ffc7cf0f8a1ddd87dedbb46a7abf0  rfc10073/testvectors.json
```

## Wycheproof

- Source: https://github.com/C2SP/wycheproof/tree/cb2308fa39a7451e03405ef4796d62dc9924d82d
- Licence: Apache-2.0, wycheproof/LICENSE.
- Suite files only. Left out for size: ML-KEM-768 encaps and keygen_seed, ML-DSA-65 sign_seed and sign_noseed, other ML-KEM/ML-DSA parameter sets. Also left out: all other algorithms, and the x25519 asn/jwk/pem variants. No plain SHA-2 or SHA-3 hash vectors are included (only HMAC and HKDF).

```
58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd  wycheproof/LICENSE
985e5ecc172e181eaf49e89508b9470dcf478002eb7e8559c707eb42dc97dfe7  wycheproof/testvectors_v1/aes_gcm_test.json
fe61d25f90e1bde4461d00eafe61049e5f29bd999f36b766df9cda90906ad53d  wycheproof/testvectors_v1/chacha20_poly1305_test.json
ea80ffebac085e21cb9d3e903e7fa2b448d96702da5b31f061d0b83b430b74b3  wycheproof/testvectors_v1/ed25519_test.json
bb2b462a38b251cb52a2aede706d6d4b62b26864f4e80c95497507ddb07c5f1e  wycheproof/testvectors_v1/hkdf_sha256_test.json
69ff6ea3657bb9c1b8cdffbbb4e7832353d08fd15c0d9997b03f7a6b180e3678  wycheproof/testvectors_v1/hkdf_sha384_test.json
2d201cfa61d1bf95e6f5d07d96634b4a348b31e8eaa277ad7c8d09677b7a743f  wycheproof/testvectors_v1/hmac_sha256_test.json
28b9776e979dd755d852ca471043ea6cedce8b15f7a28abdf6ea9efd982b43c0  wycheproof/testvectors_v1/hmac_sha384_test.json
1ca235f61928421a173a171780beb00264ae9155dc33c52a11e1766cc7979034  wycheproof/testvectors_v1/mldsa_65_verify_test.json
e4438ab7d4dd7b6ace7165e45aeed4403082f981f86300c8369f69d3d071060a  wycheproof/testvectors_v1/mlkem_768_semi_expanded_decaps_test.json
c59c067ae794c343df575dd90f6f7458f51881b11a22d6e9d8677c8d9ee21e90  wycheproof/testvectors_v1/mlkem_768_test.json
35c3f5231cf25cc640b524d403461deee9e49441d5d915a3a25b2c8ff5adbe7d  wycheproof/testvectors_v1/x25519_test.json
```

## CCTV

- Source: https://github.com/C2SP/CCTV/tree/b88c4b206254ac543df240097e0f1fcc6a664821
- Licence: ML-KEM is CC0 1.0 (CCTV/ML-KEM/README.md). ed25519 is BSD-3-Clause (CCTV/ed25519/LICENSE).
- ML-KEM-768 and Ed25519 only.
- Left out: other ML-KEM parameter sets, all of ML-DSA (its accumulated vectors state no licence), ML-DSA benchmark inputs, generator code, and the other directories (age, keygen, jq255, kopis, sequencehash, cocktail-dkg, RFC6979).

```
97c8e10fe83d4512edf8d37d8344cdc4a6dde321bac22a098b2ef3793cc3dd4d  CCTV/ML-KEM/README.md
4cdeed48a917ec2825a49a03815c31692d51b4be0b6850a0abc56cb39bab1f84  CCTV/ML-KEM/intermediate/ML-KEM-768.txt
22308df988866e2731c9b79bfa0ce754ea962a77b198436d56bde6481a526af7  CCTV/ML-KEM/modulus/ML-KEM-768.txt.gz
2b09aa46d8b1c7b9a549a25f009cbd3937b98df177e868d3eb6395930079e4fa  CCTV/ML-KEM/strcmp/ML-KEM-768.txt
fede6f787581dc708e5c3337d7e49de33333d23023470668cd0588b65ad0ba90  CCTV/ML-KEM/unluckysample/ML-KEM-768.txt
97f3840ffed315d5fb4afbe58b6d194c69a992ed5b24c5b50472a9dc96218562  CCTV/README.md
9fe727c21f00a770a683a4c8491bf24203ec839628bad09b026258c5afc17076  CCTV/ed25519/LICENSE
12889cbe441ce9da56fc65aa00b9d16f02ecdbcb8bb19d706ac35e92380d93d0  CCTV/ed25519/README.md
b38e84caf3e7e89170ff520292dbeae421b0a794c27408ce5ce973018fe3d7f9  CCTV/ed25519/ed25519vectors.json
```
