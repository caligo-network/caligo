use crate::lexer::{self, Kind, Language, Token};
use crate::report::{Failure, Finding, Outcome, done, finding, say};
use crate::{notices, tools};
use std::collections::BTreeSet;

const FIX: &str = "delete the comment, or move what it says into a README or docs/";

pub fn run(args: &[String]) -> Outcome {
    if args.is_empty() {
        return Err(Failure::Usage("usage: comment-scan <path>...".into()));
    }
    let top = tools::top()?;
    let licensed: BTreeSet<String> = notices::licensed_files(&top)?.into_iter().collect();
    let mut files = BTreeSet::new();
    for path in args {
        let matched = tools::listed(&top, std::slice::from_ref(path))?;
        if matched.is_empty() {
            say(&format!(
                "comment-scan: {} matches no file",
                path.escape_debug()
            ))?;
        }
        files.extend(matched);
    }
    if files.is_empty() {
        return Err(Failure::Tool("comment-scan: no file to read".into()));
    }
    let listed = files.len();
    let mut findings = Vec::new();
    let mut read = 0;
    for file in &files {
        if skipped(file) {
            continue;
        }
        if tools::too_large(&top, file) {
            findings.push(finding(
                file,
                0,
                "too-large",
                "the file is over 64 MiB",
                "split it",
            ));
            continue;
        }
        let source = tools::read(&top, file)?;
        let first = source
            .split(|byte| *byte == b'\n')
            .next()
            .unwrap_or_default();
        if let Some(language) = lexer::language(file, first) {
            read += 1;
            findings.extend(scan(file, language, &source, licensed.contains(file)));
        }
    }
    say(&format!(
        "comment-scan: {read} source files read, {listed} files listed"
    ))?;
    done(findings)
}

fn skipped(file: &str) -> bool {
    file.starts_with("vectors/external/") || file == "Cargo.lock" || file.ends_with("/Cargo.lock")
}

fn scan(file: &str, language: Language, source: &[u8], licensed: bool) -> Vec<Finding> {
    let tokens = match lexer::tokens(language, source) {
        Ok(tokens) => tokens,
        Err(line) => {
            let why = "a string or comment that starts here does not end";
            return vec![finding(file, line, "unreadable", why, "close it")];
        }
    };
    let header = if licensed {
        notice_length(&tokens, source)
    } else {
        0
    };
    let mut findings: Vec<Finding> = tokens
        .iter()
        .skip(header)
        .filter(|token| token.kind == Kind::Comment)
        .map(|token| finding(file, token.line, "comment", "a code comment", FIX))
        .collect();
    if language == Language::Rust {
        findings.extend(doc_strings(file, &tokens, source));
    }
    findings
}

fn notice_length(tokens: &[Token], source: &[u8]) -> usize {
    let header: Vec<&Token> = tokens
        .iter()
        .take_while(|token| token.kind == Kind::Comment)
        .collect();
    let text: Vec<u8> = header
        .iter()
        .flat_map(|token| token.bytes(source).to_ascii_lowercase())
        .collect();
    let has = |word: &[u8]| text.windows(word.len()).any(|part| part == word);
    if has(b"copyright") || has(b"licence") || has(b"license") {
        header.len()
    } else {
        0
    }
}

fn doc_strings(file: &str, tokens: &[Token], source: &[u8]) -> Vec<Finding> {
    tokens
        .windows(4)
        .filter_map(|window| {
            let [before, word, equals, text] = window else {
                return None;
            };
            let opens = matches!(before.bytes(source), b"[" | b"(" | b",");
            let doc = word.bytes(source) == b"doc" && equals.bytes(source) == b"=";
            (opens && doc && text.kind == Kind::Text).then(|| {
                let why = "a doc attribute with its text in the source is a code comment";
                let fix = "put the text into the README and use include_str!";
                finding(file, word.line, "comment", why, fix)
            })
        })
        .collect()
}
