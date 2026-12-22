#[cfg(test)]
mod common;

use common::{Checked, Fixture, Shown, package, repository, shown, slot};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const FREE: &str = "MIT OR Apache-2.0";
const LIB: &str = "crates/one/src/lib.rs";
const LOG: &str = "macro_rules! info { ($($part:tt)*) => { drop(format!($($part)*)); }; }\n";
const LEAK: &str = "pub fn told(addr: std::net::IpAddr) { info!(\"{}\", addr); }\n";
const SAFE: &str = "pub fn told(count: u8) { info!(\"{}\", count); }\n";
const LINT: &str = "pub fn size(a: Option<u8>) -> u8 { a.map(|b| b / 2).unwrap_or(0) }\n";

fn copy_checks(fixture: &Fixture) -> Checked {
    let checks = repository().join("checks");
    for file in ["clippy.args", "clippy.toml", "sgconfig.yml"] {
        let text = std::fs::read_to_string(checks.join(file))?;
        fixture.write(&format!("checks/{file}"), &text)?;
    }
    for entry in std::fs::read_dir(checks.join("ast-grep"))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(entry.path())?;
        fixture.write(&format!("checks/ast-grep/{name}"), &text)?;
    }
    fixture.write("checks/baseline.json", "[]\n")
}

fn checkout(name: &str) -> Checked<Fixture> {
    let fixture = Fixture::new(name)?;
    copy_checks(&fixture)?;
    let deny = std::fs::read_to_string(repository().join("deny.toml"))?;
    fixture.write("deny.toml", &deny)?;
    let manifest =
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"fuzz\"]\n";
    fixture.write("Cargo.toml", manifest)?;
    for member in ["one", "two", "caligo-ffi"] {
        fixture.write(
            &format!("crates/{member}/Cargo.toml"),
            &package(member, FREE, ""),
        )?;
        fixture.write(&format!("crates/{member}/src/lib.rs"), "")?;
    }
    let ledger = "## Unsafe blocks\n\n| File | Function | Invariant | Miri test |\n|---|---|---|---|\n\n\
                  ## Tests Miri does not run\n\n| File | Test | Reason |\n|---|---|---|\n";
    fixture.write("docs/unsafe-ledger.md", ledger)?;
    let bins = "[workspace]\n\n[[bin]]\nname = \"cell\"\npath = \"fuzz_targets/cell.rs\"\n";
    fixture.write("fuzz/Cargo.toml", &package("caligo-fuzz", FREE, bins))?;
    fixture.write("fuzz/fuzz_targets/cell.rs", "fn main() {}\n")?;
    fixture.lock("Cargo.toml")?;
    fixture.lock("fuzz/Cargo.toml")?;
    fixture.commit("Add a workspace")?;
    fixture.git(&["checkout", "--quiet", "-b", "work"])?;
    Ok(fixture)
}

fn hook(fixture: &Fixture, payload: &Value) -> Checked<Shown> {
    fixture.xtask_with(&["check-edit", "--hook"], &payload.to_string(), &[])
}

fn edit(fixture: &Fixture, file: &Path) -> Checked<Shown> {
    hook(
        fixture,
        &json!({
            "hook_event_name": "PostToolUse",
            "cwd": fixture.root,
            "tool_input": { "file_path": file },
        }),
    )
}

fn stop(fixture: &Fixture) -> Checked<Shown> {
    hook(
        fixture,
        &json!({ "hook_event_name": "Stop", "cwd": fixture.root }),
    )
}

fn planted_rule(fixture: &Fixture, text: &str, found: bool) -> Checked {
    fixture.write("rule.rs", text)?;
    let output = fixture
        .command("ast-grep")
        .args([
            "scan",
            "-c",
            "checks/sgconfig.yml",
            "--json=stream",
            "rule.rs",
        ])
        .output()?;
    assert_eq!(output.stdout.is_empty(), !found, "{text}");
    fixture.delete("rule.rs")
}

#[test]
fn selftest_check_edit_classes() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("check-classes")?;
    fixture.xtask(&["check-edit", LIB])?.passes();
    let ffi = "crates/caligo-ffi/src/lib.rs";
    let cell = "fuzz/fuzz_targets/cell.rs";
    let unwrap = "pub fn first(a: &[u8]) -> u8 { *a.first().unwrap() }\n";
    let complex = "pub fn on(a: bool) -> bool { a == true }\n";
    let compare = "pub fn same(mac: u8, other: u8) -> bool { mac == other }\n";
    let secret = "pub fn told(link_secret: u8) { info!(\"{}\", link_secret); }\n";
    for (file, text, rule) in [
        (
            LIB,
            "pub fn a() -> u8 { \"\" }\n".to_owned(),
            "compile-error",
        ),
        (LIB, LINT.to_owned(), "clippy::map_unwrap_or"),
        (LIB, unwrap.to_owned(), "clippy::unwrap_used"),
        (LIB, complex.to_owned(), "clippy::bool_comparison"),
        (LIB, format!("{LOG}{LEAK}"), "no-address-in-log"),
        (LIB, format!("{LOG}{secret}"), "no-secret-in-log"),
        (LIB, compare.to_owned(), "constant-time-compare"),
        (
            LIB,
            "pub struct LinkSecret(pub [u8; 32]);\n".to_owned(),
            "zeroize-key-type",
        ),
        (
            ffi,
            "pub fn a() { unsafe { b() } }\nunsafe fn b() {}\n".to_owned(),
            "unsafe-not-in-ledger",
        ),
        (
            LIB,
            "pub fn a() { unsafe { b() } }\nunsafe fn b() {}\n".to_owned(),
            "unsafe-outside-ffi",
        ),
        (
            cell,
            format!("{LINT}fn main() {{ size(None); }}\n"),
            "clippy::map_unwrap_or",
        ),
    ] {
        let before = std::fs::read_to_string(fixture.root.join(file))?;
        fixture.write(file, &text)?;
        let result = fixture.xtask(&["check-edit", file])?;
        result.fails_with(&[rule]);
        assert!(result.has(file, rule), "{}", result.stdout);
        fixture.write(file, &before)?;
        fixture.xtask(&["check-edit", file])?.passes();
    }

    for compare in [
        "mac[..16] == other[..16]",
        "key == other",
        "tag == computed",
        "mac_key == other",
        "other != a.tag[1..]",
    ] {
        planted_rule(&fixture, &format!("fn a() -> bool {{ {compare} }}\n"), true)?;
    }
    for name in ["ChainKey", "SymmetricKey", "MacKey"] {
        planted_rule(&fixture, &format!("pub struct {name}([u8; 32]);\n"), true)?;
    }
    for clean in [
        "fn a() -> bool { tag == 3 || tag == TLV_END || tag == Tag::Relay || key == \"File\" }\n",
        "fn a() -> bool { public_key == other || a.verifying_key.as_bytes() == b }\n",
        "pub struct PublicKey([u8; 32]);\npub struct VerifyingKey([u8; 32]);\n",
        "pub struct ChainKey(Zeroizing<[u8; 32]>);\n",
    ] {
        planted_rule(&fixture, clean, false)?;
    }

    let tested = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {\n        \
                  assert_eq!(\"1\".parse::<u8>().unwrap(), 1);\n    }\n}\n";
    fixture.write(LIB, tested)?;
    fixture.xtask(&["check-edit", LIB])?.passes();

    let manifest = "crates/caligo-ffi/Cargo.toml";
    let needs = "[dependencies]\nhelper = { path = \"../helper\" }";
    fixture.write(
        "crates/helper/Cargo.toml",
        &package("helper", "MPL-2.0", ""),
    )?;
    fixture.write("crates/helper/src/lib.rs", "")?;
    fixture.write(manifest, &package("caligo-ffi", FREE, needs))?;
    let stale = fixture.xtask(&["check-edit", manifest])?;
    assert_eq!(stale.code, Some(2));
    assert!(stale.has("Cargo.lock", "stale-lock"), "{}", stale.stdout);
    fixture.lock("Cargo.toml")?;
    let copyleft = fixture.xtask(&["check-edit", manifest])?;
    assert_eq!(copyleft.code, Some(2));
    let rules = copyleft.rules();
    assert!(rules.contains("licence"), "{rules:?}");
    assert!(rules.contains("deny::rejected"), "{rules:?}");
    Ok(())
}

#[test]
fn selftest_check_edit_payloads() -> Checked {
    let fixture = checkout("check-payloads")?;
    for payload in [
        json!({}),
        json!({ "hook_event_name": "PreToolUse" }),
        json!({ "hook_event_name": "PostToolUse", "cwd": fixture.root }),
    ] {
        let result = hook(&fixture, &payload)?;
        result.fails_with(&["checker-error"]);
        assert_eq!(result.stdout, "");
    }
    fixture
        .xtask_with(&["check-edit", "--hook"], "{", &[])?
        .fails_with(&["checker-error"]);
    fixture
        .xtask(&["check-edit", "--max-rss-gib", "0", LIB])?
        .says("usage");
    fixture.xtask(&["check-edit", "--hook", LIB])?.says("usage");
    Ok(())
}

#[test]
fn selftest_check_edit_incomplete() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("check-incomplete")?;
    fixture.write(LIB, "pub mod other;\n")?;
    let other = "crates/one/src/other.rs";
    fixture.write(other, LINT)?;
    let result = fixture.xtask(&["check-edit", LIB])?;
    result.fails_with(&["check-incomplete"]);
    assert!(result.has(other, "check-incomplete"), "{}", result.stdout);
    let stopped = stop(&fixture)?;
    stopped.fails_with(&["clippy::map_unwrap_or"]);
    assert!(stopped.has(other, "clippy::map_unwrap_or"));
    fixture.write(other, "pub fn a() -> u8 { \"\" }\n")?;
    let broken = fixture.xtask(&["check-edit", LIB])?;
    broken.fails_with(&["compile-error"]);
    assert!(broken.has(other, "compile-error"));
    Ok(())
}

#[test]
fn selftest_check_edit_outside() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("check-outside")?;
    let tree = fixture.root.join("target/tree");
    fixture.git(&["worktree", "add", "--quiet", "target/tree", "main"])?;
    edit(&fixture, &tree.join(LIB))?.fails_with(&["outside-checkout"]);
    edit(&fixture, &tree.join("docs/unsafe-ledger.md"))?.passes();
    let link = fixture.root.join("target/link");
    symlink(&tree, &link)?;
    edit(&fixture, &link.join(LIB))?.fails_with(&["outside-checkout"]);
    edit(&fixture, &PathBuf::from("/nowhere/caligo").join(LIB))?.fails_with(&["outside-checkout"]);
    edit(&fixture, Path::new("/nowhere/other/main.rs"))?.passes();

    fixture.write("ignored/a.rs", LINT)?;
    edit(&fixture, &fixture.root.join("ignored/a.rs"))?.passes();
    fixture.write("vectors/external/a.rs", &format!("{LOG}{LEAK}"))?;
    edit(&fixture, &fixture.root.join("vectors/external/a.rs"))?.passes();
    fixture.write(LIB, LINT)?;
    edit(&fixture, Path::new(LIB))?.fails_with(&["clippy::map_unwrap_or"]);
    edit(
        &fixture,
        &fixture.root.join("docs/../crates/one/src/lib.rs"),
    )?
    .fails_with(&["clippy::map_unwrap_or"]);
    Ok(())
}

#[test]
fn selftest_check_edit_stop_scope() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("check-stop")?;
    let open = fixture.root.join("target/open-findings.json");
    stop(&fixture)?.passes();
    assert!(!open.exists());

    fixture.write(LIB, LINT)?;
    fixture.commit("Add a lint")?;
    let committed = stop(&fixture)?;
    committed.fails_with(&["clippy::map_unwrap_or"]);
    assert_eq!(committed.stdout, "");
    let saved: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&open)?)?;
    assert_eq!(saved, committed.findings());
    fixture.write(LIB, "")?;
    stop(&fixture)?.passes();
    assert!(!open.exists());

    fixture.write(
        "crates/two/src/bin/new.rs",
        &format!("{LOG}{LEAK}fn main() {{}}\n"),
    )?;
    let untracked = stop(&fixture)?;
    assert_eq!(untracked.code, Some(2));
    assert!(untracked.has("crates/two/src/bin/new.rs", "no-address-in-log"));
    fixture.delete("crates/two/src/bin/new.rs")?;
    stop(&fixture)?.passes();

    fixture.git(&["branch", "-D", "main"])?;
    stop(&fixture)?.fails_with(&["checker-error"]);
    assert!(open.exists());
    Ok(())
}

#[test]
fn selftest_check_edit_limits() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("check-limits")?;
    let hungry = "fn main() {\n    let block = vec![1_u8; 1_300_000_000];\n    \
                  std::thread::sleep(std::time::Duration::from_secs(60));\n    \
                  assert_eq!(block.len(), 1_300_000_000);\n}\n";
    fixture.write("crates/one/build.rs", hungry)?;
    let started = Instant::now();
    let result = fixture.xtask(&["check-edit", "--max-rss-gib", "1", LIB])?;
    result.fails_with(&["rss-limit"]);
    assert!(started.elapsed() < Duration::from_secs(50));
    Ok(())
}

#[test]
fn selftest_check_edit_baseline() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("check-baseline")?;
    fixture.write(LIB, LINT)?;
    let blob = fixture.git(&["hash-object", LIB])?;
    let entry = json!([{ "rule": "clippy::map_unwrap_or", "file": LIB, "blob": blob }]);
    fixture.write("checks/baseline.json", &entry.to_string())?;
    fixture
        .xtask(&["check-edit", LIB])?
        .fails_with(&["clippy::map_unwrap_or"]);
    fixture.commit("Silence it")?;
    stop(&fixture)?.fails_with(&["clippy::map_unwrap_or"]);

    fixture.git(&["branch", "-f", "main", "work"])?;
    fixture.xtask(&["check-edit", LIB])?.passes();
    fixture.append(LIB, "\n")?;
    fixture
        .xtask(&["check-edit", LIB])?
        .fails_with(&["clippy::map_unwrap_or"]);
    Ok(())
}

fn send(pipe: &mut impl Write, message: &Value) -> Checked {
    let text = message.to_string();
    write!(pipe, "Content-Length: {}\r\n\r\n{text}", text.len())?;
    Ok(pipe.flush()?)
}

fn receive(pipe: &mut impl BufRead) -> Checked<Value> {
    let mut length = 0;
    loop {
        let mut line = String::new();
        if pipe.read_line(&mut line)? == 0 {
            return Err("the server closed its output".into());
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse()?;
        }
        if line == "\r\n" {
            break;
        }
    }
    let mut body = vec![0; length];
    pipe.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

fn diagnosed(fixture: &Fixture, text: &str) -> Checked<Vec<String>> {
    let mut server = fixture
        .command("ast-grep")
        .args(["lsp", "-c", "checks/sgconfig.yml"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = server.stdin.take().ok_or("no stdin")?;
    let mut output = BufReader::new(server.stdout.take().ok_or("no stdout")?);
    let (sender, messages) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        while let Ok(message) = receive(&mut output) {
            if sender.send(message).is_err() {
                break;
            }
        }
    });
    let root = format!("file://{}", fixture.root.display());
    let uri = format!("{root}/a.rs");
    send(
        &mut input,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "processId": null, "rootUri": root, "capabilities": {},
            "workspaceFolders": [{ "uri": root, "name": "a" }],
        }}),
    )?;
    let end = Instant::now() + Duration::from_secs(20);
    let found = loop {
        let message = messages.recv_timeout(end.saturating_duration_since(Instant::now()))?;
        let method = message.get("method").and_then(Value::as_str);
        match (method, message.get("id")) {
            (None, Some(_)) => {
                send(
                    &mut input,
                    &json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
                )?;
                send(
                    &mut input,
                    &json!({ "jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                        "textDocument": { "uri": uri, "languageId": "rust", "version": 1, "text": text },
                    }}),
                )?;
            }
            (Some(_), Some(id)) => {
                send(
                    &mut input,
                    &json!({ "jsonrpc": "2.0", "id": id, "result": null }),
                )?;
            }
            (Some("textDocument/publishDiagnostics"), None) => {
                let list = message
                    .pointer("/params/diagnostics")
                    .and_then(Value::as_array);
                break list
                    .ok_or("no diagnostics")?
                    .iter()
                    .filter_map(|one| one.get("code")?.as_str().map(str::to_owned))
                    .collect();
            }
            _ => {}
        }
    };
    server.kill()?;
    server.wait()?;
    reader.join().map_err(|_| "the reader failed")?;
    Ok(found)
}

#[test]
fn selftest_ast_grep_lsp() -> Checked {
    let fixture = Fixture::new("ast-grep-lsp")?;
    copy_checks(&fixture)?;
    let leak = diagnosed(&fixture, LEAK)?;
    assert_eq!(leak, ["no-address-in-log"]);
    let clean = diagnosed(&fixture, SAFE)?;
    assert!(clean.is_empty(), "{clean:?}");
    Ok(())
}

fn script(path: &Path, text: &str) -> Checked {
    std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    std::fs::write(path, text)?;
    Ok(std::fs::set_permissions(
        path,
        std::fs::Permissions::from_mode(0o755),
    )?)
}

#[test]
fn hook_blocks_then_passes() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("hook")?;
    script(&fixture.root.join("scripts/xc"), "#!/bin/sh\nexit 99\n")?;
    fixture.commit("Add a launcher that is not to be used")?;
    fixture.git(&["branch", "-f", "main", "work"])?;
    let project = fixture.root.join("target/project");
    let marker = project.join("called");
    let binary = env!("CARGO_BIN_EXE_xtask");
    let shim = format!(
        "#!/bin/sh\ntouch \"$CLAUDE_PROJECT_DIR/called\"\n[ \"$1\" = xtask ] || exit 98\nshift\nexec {binary} \"$@\"\n"
    );
    script(&project.join("scripts/xc"), &shim)?;
    let live = project.join(".claude/checker-live");
    let hooks = std::fs::read_to_string(repository().join("checks/claude-hooks.json"))?;
    let hooks: Value = serde_json::from_str(&hooks)?;
    let fire = |event: &str, extra: Value| -> Checked<Shown> {
        let line = hooks
            .pointer(&format!("/{event}/0/hooks/0/command"))
            .and_then(Value::as_str)
            .ok_or("no such hook")?;
        let mut payload = json!({ "hook_event_name": event, "cwd": fixture.root });
        let fields = payload.as_object_mut().ok_or("no object")?;
        fields.extend(extra.as_object().ok_or("no object")?.clone());
        let mut command: Command = fixture.command("sh");
        command
            .args(["-c", line])
            .env("CLAUDE_PROJECT_DIR", &project);
        shown(command, &payload.to_string())
    };
    let file = json!({ "tool_input": { "file_path": fixture.root.join(LIB) } });

    fixture.write(LIB, &format!("{LOG}{LEAK}"))?;
    fire("PostToolUse", file.clone())?.passes();
    fire("Stop", json!({}))?.passes();
    assert!(!marker.exists());

    script(&live, "")?;
    let blocked = fire("PostToolUse", file.clone())?;
    blocked.fails_with(&["no-address-in-log"]);
    assert!(marker.exists());
    for active in [false, true] {
        let again = json!({ "stop_hook_active": active });
        fire("Stop", again.clone())?.fails_with(&["no-address-in-log"]);
        fire("SubagentStop", again)?.fails_with(&["no-address-in-log"]);
    }
    fixture.write(LIB, &format!("{LOG}{SAFE}"))?;
    fire("PostToolUse", file.clone())?.passes();
    fire("Stop", json!({}))?.passes();

    fixture.git(&["checkout", "--quiet", "--", LIB])?;
    std::fs::remove_file(&marker)?;
    fire("Stop", json!({}))?.passes();
    assert!(!marker.exists(), "a clean checkout needs no check");

    fixture.write(LIB, &format!("{LOG}{SAFE}"))?;
    script(&project.join("scripts/xc"), "#!/bin/sh\nexit 101\n")?;
    assert_eq!(fire("PostToolUse", file)?.code, Some(2));
    assert_eq!(fire("Stop", json!({}))?.code, Some(2));
    Ok(())
}

#[test]
fn launcher_hides_ssh() -> Checked {
    let home = std::env::var_os("XC_REAL_HOME").ok_or("run this test through scripts/xc")?;
    let home = PathBuf::from(home);
    assert!(home.is_absolute());
    assert!(!home.join(".ssh").try_exists()?);
    Ok(())
}

#[test]
fn lint_set_matches_readme() -> Checked {
    let checks = repository().join("checks");
    let readme = std::fs::read_to_string(checks.join("README.md"))?;
    let shown: Vec<&str> = readme
        .lines()
        .filter(|line| line.starts_with("-D"))
        .collect();
    let used = std::fs::read_to_string(checks.join("clippy.args"))?;
    let used: Vec<&str> = used.lines().collect();
    assert_eq!(shown, used);
    assert!(used.contains(&"-Dwarnings"));
    let hooks = std::fs::read_to_string(checks.join("claude-hooks.json"))?;
    let hooks: Value = serde_json::from_str(&hooks)?;
    for event in ["PostToolUse", "Stop", "SubagentStop"] {
        assert!(hooks.get(event).is_some(), "{event}");
    }
    Ok(())
}

#[test]
fn selftest_ci_ast_grep_reads_ignored_files() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("ci-ast-grep")?;
    let leak = "crates/one/src/leak.rs";
    fixture.write(leak, &format!("{LOG}{LEAK}"))?;
    fixture.write("crates/one/.ignore", "src\n")?;
    let result = fixture.xtask(&["ci"])?;
    assert!(result.has(leak, "no-address-in-log"), "{}", result.stderr);
    fixture.write(leak, &format!("{LOG}{SAFE}"))?;
    let clean = fixture.xtask(&["ci"])?;
    assert!(
        clean.stdout.contains("ci: pass ast-grep"),
        "{}",
        clean.stderr
    );
    assert!(
        clean.stdout.contains("ast-grep: 5 files"),
        "{}",
        clean.stdout
    );
    Ok(())
}

const HIDDEN_FROM_MIRI: &str = r##"
pub mod pointers;
#[cfg(test)]
mod other { #[test] fn covers() {} }
#[cfg(all(test, not(miri)))]
mod no_miri { #[test] fn covers() {} }
#[cfg(windows)]
#[path = "checks_win.rs"]
mod on_windows;
#[cfg(test)]
#[cfg_attr(debug_assertions, cfg(windows))]
mod in_module { #[test] fn covers() {} }
#[cfg(test)]
mod tests {
    #[test] fn covers() {}
    #[test] #[should_panic] fn panics() { assert!(std::env::args().count() == 0); }
    #[test] #[ignore] fn ignored() {}
    #[test] #[cfg_attr(debug_assertions, ignore = "slow")] fn slow() {}
    #[test] #[cfg_attr(debug_assertions, cfg(windows))] fn gone() {}
    #[test] #[cfg_attr(not(feature = "slow"), ignore)] fn feature() {}
    #[test] #[cfg_attr(target_os = "linux", ignore)] fn linux() {}
}
"##;

#[test]
fn selftest_ci_merge_needs_each_named_test() -> Checked {
    let _slot = slot()?;
    let fixture = checkout("ci-merge")?;
    let covers = "#[test]\nfn covers() {}\n";
    fixture.write(
        "crates/caligo-wire/Cargo.toml",
        &package("caligo-wire", FREE, ""),
    )?;
    fixture.write(
        "crates/caligo-wire/src/lib.rs",
        "#[cfg(test)]\nmod wire { #[test] fn covers() {} }\n",
    )?;
    fixture.write("crates/caligo-ffi/src/lib.rs", HIDDEN_FROM_MIRI)?;
    fixture.write(
        "crates/caligo-ffi/src/pointers.rs",
        "#[test]\n#[cfg_attr(miri, ignore = \"slow\")]\nfn covers() {}\n",
    )?;
    fixture.write("crates/caligo-ffi/src/checks_win.rs", covers)?;
    fixture.write("crates/caligo-ffi/src/orphan.rs", covers)?;
    let apart = format!("#![cfg(not(miri))]\n{}", covers.replace("covers", "apart"));
    fixture.write("crates/caligo-ffi/tests/apart.rs", &apart)?;
    fixture.lock("Cargo.toml")?;
    let empty = std::fs::read_to_string(fixture.root.join("docs/unsafe-ledger.md"))?;
    let ledger = |tests: &[&str]| {
        let rows: String = tests
            .iter()
            .map(|test| format!("| a.rs | read | it holds | {test} |\n"))
            .collect();
        let ruler = "|---|---|---|---|\n";
        fixture.write(
            "docs/unsafe-ledger.md",
            &empty.replace(ruler, &format!("{ruler}{rows}")),
        )
    };
    let hidden = [
        "pointers::covers",
        "no_miri::covers",
        "on_windows::covers",
        "checks_win::covers",
        "in_module::covers",
        "tests::ignored",
        "tests::slow",
        "tests::gone",
        "tests::feature",
        "tests::linux",
        "orphan::covers",
        "apart",
        "wire::covers",
        "covers",
        "tests::cover",
    ];
    let ran = ["tests::covers", "tests::panics", "other::covers"];
    ledger(&[&ran[..], &hidden].concat())?;
    let red = fixture.xtask(&["ci", "--merge"])?;
    assert!(red.stdout.contains("ci: FAIL miri"), "{}", red.stdout);
    let named: Vec<String> = red
        .findings()
        .iter()
        .filter(|found| found.get("rule") == Some(&json!("miri-test-not-run")))
        .filter_map(|found| found.get("why")?.as_str().map(str::to_owned))
        .collect();
    assert_eq!(named.len(), hidden.len(), "{named:?}");
    for test in hidden {
        let row = format!("the row a.rs read names the test {test}, ");
        assert!(named.iter().any(|why| why.starts_with(&row)), "{test}");
    }
    ledger(&ran)?;
    let green = fixture.xtask(&["ci", "--merge"])?;
    assert!(green.stdout.contains("ci: pass miri"), "{}", green.stderr);
    Ok(())
}
