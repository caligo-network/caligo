use crate::lexer::{self, Kind, Language, Token};
use crate::report::{Failure, Finding, Outcome, done, finding, say};
use crate::{tables, tools};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const LEDGER: &str = "docs/unsafe-ledger.md";
const CRATE: &str = "crates/caligo-ffi/";
const SKIPS_MIRI: [&[u8]; 6] = [b"[", b"cfg_attr", b"(", b"miri", b",", b"ignore"];
const SWITCHES: [&[u8]; 3] = [b"ignore", b"cfg", b"cfg_attr"];
const ONLY_TESTS: [&[u8]; 5] = [b"[", b"cfg", b"(", b"test", b")"];
const COMPARED: [&[u8]; 7] = [
    b"cfg",
    b"cfg_attr",
    b"ignore",
    b"include",
    b"miri",
    b"path",
    b"test",
];
const TARGETS: [&str; 5] = ["lib", "bin", "test", "example", "bench"];

struct Block {
    file: String,
    function: String,
    line: u32,
}

struct Test {
    file: String,
    path: String,
    line: u32,
    without_miri: bool,
    ignored: bool,
    conditional: bool,
}

#[derive(Default)]
struct Source {
    blocks: Vec<Block>,
    tests: Vec<Test>,
    conditional_modules: Vec<String>,
    miri: Vec<(String, u32)>,
    elsewhere: Vec<(String, u32)>,
}

#[derive(Default)]
struct Frame {
    function: Option<String>,
    module: Option<String>,
    conditional: bool,
}

struct Audit {
    findings: Vec<Finding>,
    blocks: usize,
    rows: usize,
}

type Rows = Vec<Vec<String>>;

pub fn run(args: &[String]) -> Outcome {
    if !args.is_empty() {
        return Err(Failure::Usage("usage: unsafe-ledger".into()));
    }
    let audit = read_all(&tools::top()?)?;
    say(&format!(
        "unsafe-ledger: {} unsafe blocks, {} ledger rows",
        audit.blocks, audit.rows
    ))?;
    done(audit.findings)
}

pub fn audit(top: &Path) -> Result<Vec<Finding>, Failure> {
    read_all(top).map(|audit| audit.findings)
}

pub fn reads(file: &str) -> bool {
    file == LEDGER || is_rust(file) || is_manifest(file)
}

fn is_rust(file: &str) -> bool {
    Path::new(file)
        .extension()
        .is_some_and(|extension| extension == "rs")
}

fn is_manifest(file: &str) -> bool {
    file == "Cargo.toml" || file.ends_with("/Cargo.toml")
}

fn read_all(top: &Path) -> Result<Audit, Failure> {
    let mut findings = Vec::new();
    let mut ours = Source::default();
    let mut seen = 0;
    for file in tools::everything(top)? {
        if file.starts_with("vectors/external/") {
            continue;
        }
        if is_manifest(&file) {
            findings.extend(hidden_targets(&file, &tools::read_toml(top, &file)?));
        }
        if !is_rust(&file) {
            continue;
        }
        let source = tools::read(top, &file)?;
        let tokens = match lexer::tokens(Language::Rust, &source) {
            Ok(tokens) => tokens,
            Err(line) => {
                let why = "a string or comment that starts here does not end";
                findings.push(finding(&file, line, "unreadable", why, "close it"));
                continue;
            }
        };
        if file.starts_with(CRATE) {
            seen += 1;
            inspect(&file, &source, &tokens, &mut ours);
            continue;
        }
        let mut other = Source::default();
        inspect(&file, &source, &tokens, &mut other);
        findings.extend(other.blocks.iter().map(|block| {
            let why = "an unsafe block outside caligo-ffi";
            finding(
                &file,
                block.line,
                "unsafe-outside-ffi",
                why,
                "write safe code",
            )
        }));
        ours.elsewhere.append(&mut other.elsewhere);
    }
    if seen == 0 {
        return Err(Failure::Tool(format!("git lists no Rust file in {CRATE}")));
    }
    let (rows, excluded) = ledger(top)?;
    findings.extend(ours.miri.iter().map(|(file, line)| {
        let why = "code that depends on miri, so Miri does not run what the tests run";
        let fix = "put #[cfg_attr(miri, ignore)] on the test and list it in the ledger";
        finding(file, *line, "miri-cfg", why, fix)
    }));
    findings.extend(ours.elsewhere.iter().map(|(file, line)| {
        let why = "#[path] and include! bring in code that this gate cannot place";
        let fix = "put the module in the file that its name stands for";
        finding(file, *line, "hidden-source", why, fix)
    }));
    findings.extend(compare_blocks(&ours, &rows));
    findings.extend(compare_tests(&ours, &excluded));
    Ok(Audit {
        findings,
        blocks: ours.blocks.len(),
        rows: rows.len(),
    })
}

fn hidden_targets(file: &str, manifest: &toml::Table) -> Vec<Finding> {
    let build = manifest
        .get("package")
        .and_then(|package| package.get("build"));
    TARGETS
        .iter()
        .filter_map(|kind| manifest.get(*kind))
        .flat_map(|targets| match targets {
            toml::Value::Array(list) => list.as_slice(),
            one => std::slice::from_ref(one),
        })
        .filter_map(|target| target.get("path"))
        .chain(build)
        .filter_map(toml::Value::as_str)
        .filter(|path| !is_rust(path))
        .map(|path| {
            let why = format!("the target file {path} does not end in .rs, so this gate skips it");
            finding(file, 0, "hidden-source", why, "give the file an .rs name")
        })
        .collect()
}

fn ledger(top: &Path) -> Result<(Rows, Rows), Failure> {
    let ledger = tools::read_text(top, LEDGER)?;
    let read = |heading: &str, columns: &[&str]| {
        tables::table(&ledger, heading, columns)
            .map_err(|error| Failure::Tool(format!("{LEDGER}: {error}")))
    };
    Ok((
        read(
            "## Unsafe blocks",
            &["File", "Function", "Invariant", "Miri test"],
        )?,
        read("## Tests Miri does not run", &["File", "Test", "Reason"])?,
    ))
}

pub fn compare_run(top: &Path, events: &[u8]) -> Outcome {
    let (rows, _) = ledger(top)?;
    let ran = results(events);
    say(&format!(
        "miri: {} tests of caligo-ffi ok, {} ledger rows",
        ran.values().filter(|ok| **ok).count(),
        rows.len()
    ))?;
    done(not_run(&rows, &ran))
}

fn results(events: &[u8]) -> BTreeMap<String, bool> {
    let mut ran = BTreeMap::new();
    for line in events.split(|byte| *byte == b'\n') {
        let Ok(event) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let field = |key: &str| event.get(key).and_then(Value::as_str);
        if let (Some("test"), Some(name), Some(result @ ("ok" | "failed" | "ignored"))) =
            (field("type"), field("name"), field("event"))
        {
            *ran.entry(name.to_owned()).or_insert(true) &= result == "ok";
        }
    }
    ran
}

fn not_run(rows: &[Vec<String>], ran: &BTreeMap<String, bool>) -> Vec<Finding> {
    rows.iter()
        .filter(|row| ran.get(cell(row, 3)) != Some(&true))
        .map(|row| {
            let why = format!(
                "the row {} {} names the test {}, which Miri did not report as ok",
                cell(row, 0),
                cell(row, 1),
                cell(row, 3)
            );
            let fix = "name a test that Miri runs, by the full path that Miri prints";
            finding(LEDGER, 0, "miri-test-not-run", why, fix)
        })
        .collect()
}

fn cell(row: &[String], column: usize) -> &str {
    row.get(column).map_or("", String::as_str)
}

fn compare_blocks(ours: &Source, rows: &[Vec<String>]) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut open: Vec<&Vec<String>> = rows.iter().collect();
    for block in &ours.blocks {
        let matching = open
            .iter()
            .position(|row| cell(row, 0) == block.file && cell(row, 1) == block.function);
        if let Some(place) = matching {
            open.swap_remove(place);
        } else {
            findings.push(finding(
                &block.file,
                block.line,
                "unsafe-not-in-ledger",
                format!("an unsafe block in {} has no row", block.function),
                "remove the block, or add its row to docs/unsafe-ledger.md with a Miri test",
            ));
        }
    }
    for row in open {
        let why = format!("no unsafe block in {} {}", cell(row, 0), cell(row, 1));
        let fix = "delete the row, or correct its file and function";
        findings.push(finding(LEDGER, 0, "ledger-row-without-block", why, fix));
    }
    for row in rows {
        let place = format!("{} {}", cell(row, 0), cell(row, 1));
        if cell(row, 2).is_empty() {
            let why = format!("the row {place} states no invariant");
            findings.push(finding(LEDGER, 0, "ledger-row-empty", why, "state it"));
        }
        let named: Vec<&Test> = ours
            .tests
            .iter()
            .filter(|test| test.path == cell(row, 3))
            .collect();
        let files: BTreeSet<&str> = named.iter().map(|test| test.file.as_str()).collect();
        if files.len() > 1 {
            let why = format!("the row {place} names a test path that more than one file has");
            let fix = "rename one of the tests, because Miri does not print the file of a test";
            findings.push(finding(LEDGER, 0, "miri-test-ambiguous", why, fix));
        }
        let runs = !named.is_empty()
            && named.iter().all(|test| {
                let skipped = test.without_miri || test.ignored || test.conditional;
                !skipped && !ours.in_conditional_module(&test.path)
            });
        if !runs {
            let why = format!("the row {place} names no test that Miri runs");
            let fix = "give the full path, such as tests::reads, of a #[test] function of caligo-ffi that is not ignored and is under no cfg but cfg(test), also not through cfg_attr";
            findings.push(finding(LEDGER, 0, "miri-test-missing", why, fix));
        }
    }
    findings
}

fn compare_tests(ours: &Source, rows: &[Vec<String>]) -> Vec<Finding> {
    let mut findings = Vec::new();
    let skipped: Vec<&Test> = ours.tests.iter().filter(|test| test.without_miri).collect();
    for test in &skipped {
        let listed = rows
            .iter()
            .any(|row| cell(row, 0) == test.file && cell(row, 1) == test.path);
        if !listed {
            let why = format!("Miri skips {} and the ledger does not say so", test.path);
            let fix = "add the test and its reason to the second table of docs/unsafe-ledger.md";
            findings.push(finding(
                &test.file,
                test.line,
                "miri-skip-not-listed",
                why,
                fix,
            ));
        }
    }
    for row in rows {
        let known = skipped
            .iter()
            .any(|test| cell(row, 0) == test.file && cell(row, 1) == test.path);
        if !known || cell(row, 2).is_empty() {
            let why = format!("the row {} {} is wrong", cell(row, 0), cell(row, 1));
            let fix = "list only tests that Miri skips, each with a reason";
            findings.push(finding(LEDGER, 0, "miri-skip-row-wrong", why, fix));
        }
    }
    findings
}

impl Source {
    fn in_conditional_module(&self, path: &str) -> bool {
        self.conditional_modules.iter().any(|module| {
            path.strip_prefix(module.as_str())
                .is_some_and(|rest| rest.starts_with("::"))
        })
    }

    fn note(&mut self, file: &str, line: u32, attribute: &[&[u8]], may_skip: bool) {
        if attribute.contains(&&b"miri"[..]) && !(may_skip && skips_miri(attribute)) {
            self.miri.push((file.to_owned(), line));
        }
        if matches!(attribute, [_, name, ..] if [&b"path"[..], b"cfg_attr"].contains(name))
            && attribute.contains(&&b"path"[..])
        {
            self.elsewhere.push((file.to_owned(), line));
        }
    }
}

fn module_of(file: &str) -> Vec<&str> {
    let inside = file.strip_prefix(CRATE).unwrap_or(file);
    let mut parts: Vec<&str> = inside.trim_end_matches(".rs").split('/').skip(1).collect();
    let is_root = match parts.as_slice() {
        [name] => inside.starts_with("tests/") || matches!(*name, "lib" | "main"),
        [_, "main"] => inside.starts_with("tests/"),
        _ => false,
    };
    if is_root {
        parts.clear();
    } else if parts.last() == Some(&"mod") {
        parts.pop();
    }
    parts
}

fn plain(word: &[u8]) -> &[u8] {
    word.strip_prefix(b"r#")
        .filter(|name| COMPARED.contains(name))
        .unwrap_or(word)
}

fn path_of(file: &str, frames: &[Frame], name: &[u8]) -> String {
    let name = String::from_utf8_lossy(name);
    let mut parts = module_of(file);
    parts.extend(frames.iter().filter_map(|frame| frame.module.as_deref()));
    parts.push(&name);
    parts.join("::")
}

fn inspect(file: &str, source: &[u8], tokens: &[Token], found: &mut Source) {
    let code: Vec<(&[u8], &Token)> = tokens
        .iter()
        .filter(|token| token.kind != Kind::Comment)
        .map(|token| (plain(token.bytes(source)), token))
        .collect();
    let word = |place: usize| code.get(place).map_or(&b""[..], |(bytes, _)| *bytes);
    let mut frames = vec![Frame::default()];
    let mut waiting: Option<String> = None;
    let mut attributes: Vec<Vec<&[u8]>> = Vec::new();
    let mut brackets = 0u32;
    let mut place = 0;
    while let Some((bytes, token)) = code.get(place) {
        match *bytes {
            b"#" if word(place + 1) == b"[" => {
                let attribute = attribute(&code, place + 1);
                place += attribute.len() + 1;
                found.note(file, token.line, &attribute, true);
                attributes.push(attribute);
            }
            b"#" if word(place + 1) == b"!" && word(place + 2) == b"[" => {
                let attribute = attribute(&code, place + 2);
                place += attribute.len() + 2;
                found.note(file, token.line, &attribute, false);
                if let Some(frame) = frames.last_mut() {
                    frame.conditional |= is_condition(&attribute);
                }
            }
            b"miri" => found.miri.push((file.to_owned(), token.line)),
            b"include" => found.elsewhere.push((file.to_owned(), token.line)),
            b"mod" if word(place + 2) == b";" => {
                if conditional(&frames, &attributes) {
                    let path = path_of(file, &frames, word(place + 1));
                    found.conditional_modules.push(path);
                }
            }
            b"fn"
                if code
                    .get(place + 1)
                    .is_some_and(|(_, next)| next.kind == Kind::Word) =>
            {
                let name = String::from_utf8_lossy(word(place + 1)).into_owned();
                if attributes
                    .iter()
                    .any(|attribute| attribute.as_slice() == [&b"["[..], b"test"])
                {
                    found.tests.push(Test {
                        file: file.to_owned(),
                        path: path_of(file, &frames, word(place + 1)),
                        line: token.line,
                        without_miri: attributes.iter().any(|attribute| skips_miri(attribute)),
                        ignored: attributes
                            .iter()
                            .any(|attribute| attribute.get(1) == Some(&&b"ignore"[..])),
                        conditional: conditional(&frames, &attributes),
                    });
                }
                attributes.clear();
                brackets = 0;
                waiting = Some(name);
            }
            b"(" | b"[" => brackets += 1,
            b")" | b"]" => brackets = brackets.saturating_sub(1),
            b";" if brackets == 0 => {
                waiting = None;
                attributes.clear();
            }
            b"{" => {
                if place > 0 && word(place - 1) == b"unsafe" {
                    let function = frames.iter().rev().find_map(|frame| frame.function.clone());
                    found.blocks.push(Block {
                        file: file.to_owned(),
                        function: function.unwrap_or_else(|| "-".to_owned()),
                        line: token.line,
                    });
                }
                frames.push(Frame {
                    function: if brackets == 0 { waiting.take() } else { None },
                    module: (place > 1 && word(place - 2) == b"mod")
                        .then(|| String::from_utf8_lossy(word(place - 1)).into_owned()),
                    conditional: attributes.iter().any(|attribute| is_condition(attribute)),
                });
                attributes.clear();
            }
            b"}" => {
                frames.pop();
                attributes.clear();
            }
            _ => {}
        }
        place += 1;
    }
}

fn attribute<'a>(code: &[(&'a [u8], &Token)], from: usize) -> Vec<&'a [u8]> {
    let mut depth = 0u32;
    code.iter()
        .skip(from)
        .map(|(bytes, _)| *bytes)
        .take_while(|bytes| {
            match *bytes {
                b"[" => depth += 1,
                b"]" => depth -= 1,
                _ => {}
            }
            depth > 0
        })
        .collect()
}

fn skips_miri(attribute: &[&[u8]]) -> bool {
    match attribute.strip_prefix(&SKIPS_MIRI) {
        Some([end]) => *end == b")",
        Some([equals, _, end]) => *equals == b"=" && *end == b")",
        _ => false,
    }
}

fn is_condition(attribute: &[&[u8]]) -> bool {
    match attribute {
        [_, name, ..] if *name == b"cfg" => attribute != ONLY_TESTS,
        [_, name, rest @ ..] if *name == b"cfg_attr" => {
            !skips_miri(attribute) && rest.iter().any(|word| SWITCHES.contains(word))
        }
        _ => false,
    }
}

fn conditional(frames: &[Frame], attributes: &[Vec<&[u8]>]) -> bool {
    frames.iter().any(|frame| frame.conditional)
        || attributes.iter().any(|attribute| is_condition(attribute))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str) -> Source {
        let mut found = Source::default();
        if let Ok(tokens) = lexer::tokens(Language::Rust, source.as_bytes()) {
            inspect("a.rs", source.as_bytes(), &tokens, &mut found);
        }
        found
    }

    #[test]
    fn blocks_belong_to_the_innermost_function() {
        let found = read(
            "static A: u8 = unsafe { b() };
             impl C { unsafe fn d(e: [u8; 4]) -> u8 { let f = \"unsafe {\"; unsafe { g() } } }
             unsafe impl Send for C {}
             unsafe extern \"C\" { fn h(); }
             fn i() { fn j() { unsafe {} } let k = || { unsafe {} }; }",
        );
        let functions: Vec<&str> = found
            .blocks
            .iter()
            .map(|block| block.function.as_str())
            .collect();
        assert_eq!(functions, ["-", "d", "j", "i"]);
    }

    #[test]
    fn tests_know_whether_miri_runs_them() {
        let found = read(
            "#[test] fn a() {}
             #[cfg_attr(miri, ignore = \"slow\")] #[test] pub fn b() {}
             #[test] #[ignore] fn c() {}
             #[cfg(test)] fn d() {}
             struct S { #[cfg(windows)] a: u8 }
             #[cfg(test)] mod f { #[test] fn g() {} }
             #[cfg(loom)] mod h { mod i { #[test] fn j() {} } mod k; }
             mod l { #![cfg(windows)] #[test] fn m() {} }
             #[test] #[cfg(unix)] fn n() {}
             #[test] #[cfg_attr(debug_assertions, ignore = \"slow\")] fn o() {}
             #[test] #[cfg_attr(unix, allow(dead_code), cfg(windows))] fn p() {}
             #[cfg_attr(unix, cfg_attr(unix, cfg(windows)))] mod q { #[test] fn r() {} }
             mod s { #![cfg_attr(unix, cfg(windows))] #[test] fn t() {} }
             #[test] #[cfg_attr(unix, allow(dead_code))] fn w() {}",
        );
        let shown: Vec<(&str, bool, bool, bool)> = found
            .tests
            .iter()
            .map(|test| {
                let path = test.path.as_str();
                (path, test.without_miri, test.ignored, test.conditional)
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("a", false, false, false),
                ("b", true, false, false),
                ("c", false, true, false),
                ("f::g", false, false, false),
                ("h::i::j", false, false, true),
                ("l::m", false, false, true),
                ("n", false, false, true),
                ("o", false, false, true),
                ("p", false, false, true),
                ("q::r", false, false, true),
                ("s::t", false, false, true),
                ("w", false, false, false),
            ]
        );
        assert!(found.miri.is_empty());
        assert!(found.elsewhere.is_empty());
        assert!(found.in_conditional_module("h::k::a"));
        assert!(found.in_conditional_module("h::k::b::a"));
        assert!(!found.in_conditional_module("k::a"));
        assert!(!found.in_conditional_module("h::kept::a"));
    }

    #[test]
    fn a_file_gives_its_module_path() {
        for (file, path) in [
            ("src/lib.rs", "a"),
            ("src/b.rs", "b::a"),
            ("src/b/mod.rs", "b::a"),
            ("src/b/lib.rs", "b::lib::a"),
            ("tests/b.rs", "a"),
            ("tests/b/mod.rs", "b::a"),
            ("tests/b/main.rs", "a"),
            ("tests/b/c/main.rs", "b::c::main::a"),
            ("src/b/main.rs", "b::main::a"),
        ] {
            assert_eq!(path_of(&format!("{CRATE}{file}"), &[], b"a"), path);
        }
    }

    #[test]
    fn a_raw_keyword_is_a_plain_name() {
        let found = read("fn a() { let b = r#unsafe { c: 1 }; } #[r#test] fn r#try() {}");
        assert!(found.blocks.is_empty());
        let paths: Vec<&str> = found.tests.iter().map(|test| test.path.as_str()).collect();
        assert_eq!(paths, ["r#try"]);
    }

    struct Checkout(std::path::PathBuf);

    impl Drop for Checkout {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    impl Checkout {
        fn new(name: &str) -> Self {
            let folder = format!("caligo-{name}-{}", std::process::id());
            let checkout = Self(std::env::temp_dir().join(folder));
            checkout.write("crates/caligo-ffi/src/lib.rs", BLOCK);
            let ledger = format!(
                "## Unsafe blocks\n\n| File | Function | Invariant | Miri test |\n|---|---|---|---|\n{ROW}\n\
                 ## Tests Miri does not run\n\n| File | Test | Reason |\n|---|---|---|\n"
            );
            checkout.write(LEDGER, &ledger);
            tools::text(&checkout.0, "git", &["init", "--quiet"]).unwrap();
            checkout
        }

        fn write(&self, file: &str, text: &str) {
            tools::write(&self.0.join(file), text.as_bytes()).unwrap();
        }

        fn found(&self) -> Vec<(String, String)> {
            let findings = audit(&self.0).unwrap();
            findings
                .into_iter()
                .map(|found| (found.file, found.rule))
                .collect()
        }
    }

    const BLOCK: &str = "pub fn read() { unsafe { b() } }\n";
    const ROW: &str = "| crates/caligo-ffi/src/lib.rs | read | b has no contract | reads |\n";

    #[test]
    fn selftest_a_test_path_in_two_files_is_a_finding() {
        let checkout = Checkout::new("two-files");
        let test = "#[test]\nfn reads() {}\n";
        checkout.write("crates/caligo-ffi/tests/abi/main.rs", test);
        assert!(checkout.found().is_empty());
        checkout.write("crates/caligo-ffi/tests/other.rs", test);
        let ambiguous = (LEDGER.to_owned(), "miri-test-ambiguous".to_owned());
        assert_eq!(checkout.found(), [ambiguous]);
        checkout.write("crates/caligo-ffi/tests/other.rs", "#[test]\nfn b() {}\n");
        assert!(checkout.found().is_empty());
    }

    #[test]
    fn selftest_source_without_an_rs_name_is_a_finding() {
        let ffi = "crates/caligo-ffi/src/raw.rs";
        let relay = "crates/caligo-relay/src/lib.rs";
        let manifest = "crates/caligo-ffi/Cargo.toml";
        let checkout = Checkout::new("rs-name");
        checkout.write("crates/caligo-ffi/tests/abi.rs", "#[test]\nfn reads() {}\n");
        checkout.write("crates/caligo-ffi/src/raw.inc", BLOCK);
        checkout.write("crates/caligo-relay/src/raw.inc", BLOCK);
        for (file, planted, clean) in [
            (ffi, "#[r#path = \"raw.inc\"]\npub mod raw;\n", "mod a {}\n"),
            (ffi, "r#include!(\"raw.inc\");\n", "mod a {}\n"),
            (relay, "#[path = \"raw.inc\"]\npub mod raw;\n", "mod a {}\n"),
            (relay, "include!(\"raw.inc\");\n", "mod a {}\n"),
            (
                manifest,
                "[lib]\npath = \"src/lib.inc\"\n",
                "[lib]\npath = \"src/lib.rs\"\n",
            ),
            (
                "fuzz/Cargo.toml",
                "[[bin]]\npath = \"a.rs\"\n\n[[bin]]\npath = \"b\"\n",
                "[dependencies]\na = { path = \"../a\" }\n",
            ),
            (
                "Cargo.toml",
                "[package]\nbuild = \"build.inc\"\n",
                "[package]\nbuild = false\n",
            ),
        ] {
            checkout.write(file, planted);
            let hidden = (file.to_owned(), "hidden-source".to_owned());
            assert_eq!(checkout.found(), [hidden], "{planted}");
            checkout.write(file, clean);
            assert!(checkout.found().is_empty(), "{clean}");
        }
    }

    #[test]
    fn an_edit_of_each_input_runs_the_gate() {
        for file in [LEDGER, "xtask/src/main.rs", "Cargo.toml", "fuzz/Cargo.toml"] {
            assert!(reads(file), "{file}");
        }
        for file in ["Cargo.lock", "README.md", "a/NotCargo.toml"] {
            assert!(!reads(file), "{file}");
        }
    }

    #[test]
    fn code_from_elsewhere_is_seen() {
        for source in [
            "#[path = \"b.rs\"] mod a;",
            "#[cfg_attr(unix, path = \"b.rs\")] mod a;",
            "mod a { #![path = \"b\"] mod c; }",
            "include!(\"b.inc\");",
            "#[r#path = \"b.inc\"] mod a;",
            "#[r#cfg_attr(unix, r#path = \"b.inc\")] mod a;",
            "r#include!(\"b.inc\");",
        ] {
            assert_eq!(read(source).elsewhere.len(), 1, "{source}");
        }
        assert!(
            read("fn path() { include_str!(\"path\"); }")
                .elsewhere
                .is_empty()
        );
    }

    #[test]
    fn a_row_needs_a_test_that_the_run_reports_as_ok() {
        let events = br#"{ "type": "suite", "event": "started", "test_count": 5 }
{ "type": "test", "event": "started", "name": "a::ran" }
{ "type": "test", "name": "a::ran", "event": "ok" }
{ "type": "test", "name": "a::skipped", "event": "ignored" }
{ "type": "test", "name": "a::broken", "event": "failed" }
{ "type": "test", "event": "started", "name": "a::hung" }
{ "type": "test", "name": "twice", "event": "ok" }
{ "type": "test", "name": "twice", "event": "ignored" }
test a::printed ... ok
"#;
        let row = |test: &str| ["f.rs", "f", "i", test].map(str::to_owned).to_vec();
        assert!(not_run(&[row("a::ran")], &results(events)).is_empty());
        for test in [
            "ran",
            "b::ran",
            "a::skipped",
            "a::broken",
            "a::hung",
            "a::printed",
            "twice",
            "",
        ] {
            let found = not_run(&[row("a::ran"), row(test)], &results(events));
            assert_eq!(found.len(), 1, "{test}");
        }
    }

    #[test]
    fn miri_may_only_switch_ignore() {
        for source in [
            "#[test] #[cfg(not(miri))] fn a() {}",
            "#[cfg(all(test, not(miri)))] mod a;",
            "#![cfg(not(miri))]",
            "fn a() { if cfg!(miri) { return; } }",
            "#[cfg_attr(miri, path = \"b.rs\")] mod a;",
            "#[cfg_attr(miri, ignore, cfg(windows))] mod a { #[test] fn b() {} }",
            "#[r#cfg(not(r#miri))] mod a;",
        ] {
            assert_eq!(read(source).miri.len(), 1, "{source}");
        }
    }
}
