# Checks

The rules that `scripts/xc xtask check-edit` and `scripts/xc xtask ci` apply, and the lists that other gates read.

| File | Used by | Holds |
|---|---|---|
| `clippy.args` | `check-edit`, `ci` | the clippy arguments, one per line |
| `clippy.toml` | clippy, through `CLIPPY_CONF_DIR` | what test code may do |
| `sgconfig.yml`, `ast-grep/` | `check-edit`, `ci`, the ast-grep language server | one file per rule |
| `baseline.json` | `check-edit`, `ci` | findings that were there before the rules |
| `claude-hooks.json` | copied by hand into `.claude/settings.json` | the hooks that run `check-edit` |
| `publish-allowlist.txt` | `privacy-scan` | the first path components that may be published |
| `identity.txt` | `privacy-scan` | the only author, committer and tagger allowed |

## Clippy

The set is versioned here, so it changes only by a commit. It repeats the `[workspace.lints.clippy]` list of `Cargo.toml`, so a crate whose manifest has no `[lints]` table is judged by the same rules. A lint that costs more than it gives is removed with the reason in the commit message.

The stricter lints that only `caligo-crypto`, `caligo-wire`, `caligo-proto` and `caligo-game` have are in their manifests, and `deps-check` fails when one is gone.

`check-edit` runs this command for the crate of an edited file. Run it once in a fresh worktree, so that the first hook finds a warm build:

```sh
scripts/xc clippy --offline --manifest-path Cargo.toml -p <crate> --all-targets --no-deps --message-format=json -- $(cat checks/clippy.args)
```

`scripts/xc` adds `--locked`, and `.cargo/config.toml` sets `CLIPPY_CONF_DIR` to this folder. `clippy.args` holds:

```text
-Dwarnings
-Dclippy::allow_attributes_without_reason
-Dclippy::cloned_instead_of_copied
-Dclippy::cognitive_complexity
-Dclippy::dbg_macro
-Dclippy::exit
-Dclippy::expect_used
-Dclippy::explicit_iter_loop
-Dclippy::get_unwrap
-Dclippy::if_not_else
-Dclippy::implicit_clone
-Dclippy::let_underscore_must_use
-Dclippy::manual_let_else
-Dclippy::map_unwrap_or
-Dclippy::mem_forget
-Dclippy::needless_continue
-Dclippy::needless_pass_by_value
-Dclippy::panic
-Dclippy::print_stderr
-Dclippy::print_stdout
-Dclippy::redundant_clone
-Dclippy::redundant_closure_for_method_calls
-Dclippy::semicolon_if_nothing_returned
-Dclippy::string_slice
-Dclippy::todo
-Dclippy::too_many_lines
-Dclippy::unimplemented
-Dclippy::uninlined_format_args
-Dclippy::unnested_or_patterns
-Dclippy::unreachable
-Dclippy::unwrap_in_result
-Dclippy::unwrap_used
```

`clippy.toml` lets tests unwrap, expect, panic, print and index. Two limits were measured. A helper function in `tests/*.rs` is exempt only inside a `#[cfg(test)]` module. `as_conversions` and `cast_possible_truncation` have no such key, so tests of `caligo-wire` and `caligo-crypto` use `try_from`.

## Add an ast-grep rule

1. Write `ast-grep/<id>.yml` with `severity: error`, a `message` that says what is wrong and a `note` that says what to do.
2. Try it with `ast-grep scan -c checks/sgconfig.yml <file>` on a file that must match and on one that nearly does.
3. Add the planted defect to `selftest_check_edit_classes` in `xtask/tests/checker.rs`.

## Baseline

An entry is `{ "rule", "file", "blob" }`. It hides that rule in that file while `git hash-object <file>` still prints `blob`; the first edit of the file ends it. `check-edit` reads the list from the merge base with `main`, so a branch cannot excuse itself. `ci` reads the list in the tree it judges.

## Known limits

1. The ast-grep rules match names and not types. `info!("{peer:?}")` with a socket address in `peer` is not found. The redacting types of `caligo-wire` and the scrubbing subscriber of `caligo-trace` are the real protection. `constant-time-compare` finds a plain `key`, `*_key` or `tag` only when the other side is no literal, constant or enum variant, and it leaves out `public_key` and `verifying_key`.
2. Yanked versions and publication dates are as good as the record in `docs/deps.md`. Nothing offline can refresh them, and review is the control for a wrong row.
3. The inside of compressed files is not scanned.
4. JavaScript, CSS, HTML and Markdown are not scanned for comments.
5. The edit hook does not see an edit made through a shell command. The stop hook does.
6. An edit in another checkout of this repository is refused with `outside-checkout`, because the launcher shows a check only its own checkout.
