use crate::lexer::{self, Kind, Language, Token};
use crate::report::{Failure, Finding, Outcome, done, finding, say};
use crate::{tables, tools};
use std::path::Path;

const LEDGER: &str = "docs/unsafe-ledger.md";
const CRATE: &str = "crates/caligo-ffi/";

struct Block {
    file: String,
    function: String,
    line: u32,
}

struct Test {
    file: String,
    name: String,
    line: u32,
    without_miri: bool,
    ignored: bool,
}

#[derive(Default)]
struct Source {
    blocks: Vec<Block>,
    tests: Vec<Test>,
}

struct Audit {
    findings: Vec<Finding>,
    blocks: usize,
    rows: usize,
}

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

fn read_all(top: &Path) -> Result<Audit, Failure> {
    let mut findings = Vec::new();
    let mut ours = Source::default();
    let mut seen = 0;
    for file in tools::everything(top)? {
        if !Path::new(&file)
            .extension()
            .is_some_and(|extension| extension == "rs")
            || file.starts_with("vectors/external/")
        {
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
    }
    if seen == 0 {
        return Err(Failure::Tool(format!("git lists no Rust file in {CRATE}")));
    }
    let ledger = tools::read_text(top, LEDGER)?;
    let read = |heading: &str, columns: &[&str]| {
        tables::table(&ledger, heading, columns)
            .map_err(|error| Failure::Tool(format!("{LEDGER}: {error}")))
    };
    let rows = read(
        "## Unsafe blocks",
        &["File", "Function", "Invariant", "Miri test"],
    )?;
    let excluded = read("## Tests Miri does not run", &["File", "Test", "Reason"])?;
    findings.extend(compare_blocks(&ours, &rows));
    findings.extend(compare_tests(&ours, &excluded));
    Ok(Audit {
        findings,
        blocks: ours.blocks.len(),
        rows: rows.len(),
    })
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
        let wanted = cell(row, 3).rsplit("::").next().unwrap_or_default();
        let runs = ours
            .tests
            .iter()
            .any(|test| test.name == wanted && !test.without_miri && !test.ignored);
        if !runs {
            let why = format!("the row {place} names no test that Miri runs");
            let fix = "name a #[test] function of caligo-ffi that Miri does not skip";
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
            .any(|row| cell(row, 0) == test.file && cell(row, 1) == test.name);
        if !listed {
            let why = format!("Miri skips {} and the ledger does not say so", test.name);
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
            .any(|test| cell(row, 0) == test.file && cell(row, 1) == test.name);
        if !known || cell(row, 2).is_empty() {
            let why = format!("the row {} {} is wrong", cell(row, 0), cell(row, 1));
            let fix = "list only tests that Miri skips, each with a reason";
            findings.push(finding(LEDGER, 0, "miri-skip-row-wrong", why, fix));
        }
    }
    findings
}

fn inspect(file: &str, source: &[u8], tokens: &[Token], found: &mut Source) {
    let code: Vec<(&[u8], &Token)> = tokens
        .iter()
        .filter(|token| token.kind != Kind::Comment)
        .map(|token| (token.bytes(source), token))
        .collect();
    let word = |place: usize| code.get(place).map_or(&b""[..], |(bytes, _)| *bytes);
    let mut frames: Vec<Option<String>> = Vec::new();
    let mut waiting: Option<String> = None;
    let mut attributes: Vec<Vec<&[u8]>> = Vec::new();
    let mut brackets = 0u32;
    let mut place = 0;
    while let Some((bytes, token)) = code.get(place) {
        match *bytes {
            b"#" if word(place + 1) == b"[" => {
                let attribute = attribute(&code, place + 1);
                place += attribute.len();
                attributes.push(attribute);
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
                        name: name.clone(),
                        line: token.line,
                        without_miri: attributes.iter().any(|attribute| skips_miri(attribute)),
                        ignored: attributes
                            .iter()
                            .any(|attribute| attribute.get(1) == Some(&&b"ignore"[..])),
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
                    let function = frames.iter().rev().flatten().next();
                    found.blocks.push(Block {
                        file: file.to_owned(),
                        function: function.map_or_else(|| "-".to_owned(), Clone::clone),
                        line: token.line,
                    });
                }
                frames.push(if brackets == 0 { waiting.take() } else { None });
                attributes.clear();
            }
            b"}" => {
                frames.pop();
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
    let has = |word: &[u8]| attribute.contains(&word);
    has(b"miri") && (has(b"ignore") || has(b"not"))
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
             #[test] #[cfg(not(miri))] fn e() {}",
        );
        let shown: Vec<(&str, bool, bool)> = found
            .tests
            .iter()
            .map(|test| (test.name.as_str(), test.without_miri, test.ignored))
            .collect();
        assert_eq!(
            shown,
            [
                ("a", false, false),
                ("b", true, false),
                ("c", false, true),
                ("e", true, false)
            ]
        );
    }
}
