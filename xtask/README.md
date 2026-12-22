# xtask

Project automation. Run it as `scripts/xc xtask <command>`, from anywhere in a checkout. It works on the checkout that holds the current directory.

Exit codes: 0 is a pass. 2 is a finding, a wrong call, a missing input or a tool that did not work. 1 is kept for the pass or fail verdict of a measuring command, such as the simulator's checks. A finding is one JSON object on a line of stderr with `file`, `line`, `rule`, `why` and `fix`; line 0 means the whole file.

A missing or empty input is a failure everywhere. No command writes a tracked file except `notices` and `publish-docs`.

## ci `[--merge]`

Runs every gate and prints a table: fmt, clippy, nextest, cargo-deny, the ast-grep rules, sdk-audit, unsafe-ledger, comment-scan, deps-check, privacy-scan, the `NOTICE` check and a 60 second fuzz run of two targets. A red step does not stop the others. `--merge` adds Miri on `caligo-wire` and `caligo-ffi`, and compares the tests that Miri reports as ok with `docs/unsafe-ledger.md`: a row whose test is not among them is `miri-test-not-run`.

## check-edit `[--hook] [--max-rss-gib <n>] [<file>]`

The live checker. With a file it checks that file and prints findings on stdout. With `--hook` it reads a hook payload on stdin: an edit checks the edited file, a stop checks every file that differs from the merge base with `main`. Without either it does what a stop does.

It runs clippy on the crate of the file, the ast-grep rules, cargo-deny and the SDK graph rules for a manifest, and the unsafe ledger for a Rust file, a `Cargo.toml` or the ledger. The rules are in `checks/`. A run stops at the memory limit (6 GiB unless given), after 100 seconds for an edit and after 150 seconds for a stop; both are findings. A stop leaves its findings in `open-findings.json` in the target folder until they are fixed.

`check-incomplete` means that the build stopped in another file before the edited one was fully checked. `outside-checkout` means that the edited file belongs to another checkout, which this run cannot see.

## sdk-audit

Counts the crates behind `caligo-ffi` for Linux, Android and Windows, build dependencies included, against the limit of 75. Fails on a GPL, LGPL or MPL crate, on a crate of the GPL side, on a C toolchain crate, on a crate with `links`, and when the notices file is out of date.

## notices `[--check]`

Writes `bindings/unity/network.caligo.sdk/THIRD-PARTY-NOTICES.txt` from the licence files of the vendored crates. `--check` compares instead of writing. A crate without a real licence text is a failure; `about.toml` can name the right file.

Both forms check `NOTICE`. Its first two lines are about the project. After them comes one block for each file that was copied from another project, with these keys, each once:

```text
File: crates/caligo-example/src/copied.rs
Origin: https://example.org/project
Source: src/original.rs
Revision: 0123456789abcdef0123456789abcdef01234567
Licence: MIT
Copyright: 2024 The authors
Changes: renamed two functions
```

## unsafe-ledger

Compares every `unsafe` block of `caligo-ffi` with `docs/unsafe-ledger.md`. A row names the file, the function, the invariant and the Miri test. Tests that Miri skips are in the second table of the ledger. An `unsafe` block in any other crate is a finding.

**The Miri run decides.** This gate reads source text. It is the fast first check, and it cannot know every reason why a test does not run, such as a file that no `mod` line includes. The Miri step of `ci --merge` compares each row with the tests that Miri reports as ok, and that comparison is the proof that a block has a Miri test.

Both compare full test paths, such as `tests::reads` for `reads` in `mod tests` of `src/lib.rs`, and `reads` for a test at the top of `tests/abi.rs` or of `tests/abi/main.rs`. Miri does not print the file of a test. So a row whose path belongs to tests in more than one file is `miri-test-ambiguous`, because one of them could hide that the other did not run. Rename one of them.

The named test must not be ignored and must be under no `cfg` but `cfg(test)`, neither on the test nor on its modules or file. A `cfg_attr` that holds `ignore`, `cfg` or `cfg_attr` counts as a `cfg`, whatever its condition. The only use of `miri` allowed in `caligo-ffi` is exactly `#[cfg_attr(miri, ignore)]`, with or without a reason; any other, `cfg!(miri)` included, is `miri-cfg`.

The gate finds code by its file name, so what brings in other files is `hidden-source` in every crate: a `#[path]` attribute, any use of the name `include`, and a target `path` or `build` script in a `Cargo.toml` that does not end in `.rs`. `vectors/external/` is not ours and is skipped. A raw name such as `r#path` counts as `path`. `r#unsafe` is a plain name and starts no block.

## comment-scan `<path>...`

Finds comments in Rust, C#, C, C++, shell, TOML, YAML, systemd units, Tamarin and ProVerif files. It lexes them, so a comment sign in a string is not a finding. A licence header is allowed at the top of a file that `NOTICE` lists. `vectors/external/` is not ours and is skipped.

## deps-check

Compares the manifests of both workspaces with the crate graph in `docs/deps.md`: a direct dependency, normal or development, that is only in one of them is `crate-graph`, and so is every build dependency. The manifests of `caligo-crypto` and `caligo-wire` must deny `indexing_slicing`, `arithmetic_side_effects`, `cast_possible_truncation` and `as_conversions`, and those of `caligo-proto` and `caligo-game` must deny `arithmetic_side_effects`; a missing one is `lint-dropped`.

Compares both lock files with the same page: each locked crate has a row, was at least 7 days old when it was locked, was not yanked and comes from crates.io. A `hazmat` feature needs a row, and each exception in `deny.toml` needs a row with an expiry date that has not passed.

## privacy-scan `[--outgoing [<commit or tag>]]`

Without a flag it scans the tracked and new files of the checkout for private network addresses, email addresses, home folders in the docs, Unity cloud ids and paths that are not on `checks/publish-allowlist.txt`.

`--outgoing` scans what a push would publish, history included: every file version, path, message and identity that the remote does not have. A signature in a tag is scanned like the rest of the tag. It also applies the private denylist, `~/.config/caligo/denylist`, one entry per line, and fails without it. A match is reported by its line number in that list and never by its text. Without a commit it reads git's pre-push lines on stdin.

## publish-docs

Copies the `.md` files of the untracked `design/` folder to `docs/design/` with everything private replaced by `[private]`. It writes nothing if anything private would remain.

## fuzz-smoke `--secs <n> <target>...`

Runs each cargo-fuzz target for that long. A crash fails, and so does a target that ran no input.

## models-check `--model <name> --log <path>`

Reads the log of a Tamarin or ProVerif run and compares it with `models/expected/<name>.toml`:

```toml
[tamarin]
lemmas = ["secrecy", "agreement"]

[proverif]
queries = ["not attacker(k[])"]
```

A result that is missing, not proved or not listed fails.

## named-tests `<crate> <prefix>...`

Passes when every prefix matches at least one test that is not ignored.

## Not built yet

`bindings`, `unity-test`, `sim`, `consensus`, `testnet-vm`, `harness` and `coverage` exit 2 and name the task that owns them.

## Tests

`tests/gates.rs` and `tests/checker.rs` run the real binary in small temporary repositories with a planted defect, require the right rule id, and then require a pass on the clean form. `launcher_hides_ssh` works only inside `scripts/xc`.
