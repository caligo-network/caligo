use crate::report::{Failure, Outcome, done, finding, say};
use crate::tools;
use serde_json::Value;

pub fn run(args: &[String]) -> Outcome {
    let [package, prefixes @ ..] = args else {
        return Err(usage());
    };
    if prefixes.is_empty() || package.starts_with('-') || prefixes.iter().any(String::is_empty) {
        return Err(usage());
    }
    let top = tools::top()?;
    let shown = tools::text(
        &top,
        "cargo",
        &[
            "nextest",
            "list",
            "--offline",
            "--locked",
            "-p",
            package,
            "--message-format",
            "json",
        ],
    )?;
    let tests = tests(&shown)
        .ok_or_else(|| Failure::Tool("cargo nextest list printed something unexpected".into()))?;
    let mut findings = Vec::new();
    for prefix in prefixes {
        let matched: Vec<bool> = tests
            .iter()
            .filter(|(name, _)| name.starts_with(prefix.as_str()))
            .map(|(_, ignored)| *ignored)
            .collect();
        let shown = prefix.escape_debug();
        if matched.is_empty() {
            let why = format!("no test of {package} starts with {shown}");
            findings.push(finding(package, 0, "no-such-test", why, "write the test"));
        } else if matched.iter().all(|ignored| *ignored) {
            let why = format!("every test that starts with {shown} is ignored");
            findings.push(finding(package, 0, "only-ignored", why, "let it run"));
        }
    }
    say(&format!(
        "named-tests: {} prefixes, {} tests in {package}",
        prefixes.len(),
        tests.len()
    ))?;
    done(findings)
}

fn usage() -> Failure {
    Failure::Usage("usage: named-tests <crate> <prefix>...".into())
}

fn tests(shown: &str) -> Option<Vec<(String, bool)>> {
    let list: Value = serde_json::from_str(shown).ok()?;
    let mut tests = Vec::new();
    for suite in list.get("rust-suites")?.as_object()?.values() {
        for (name, case) in suite.get("testcases")?.as_object()? {
            tests.push((name.clone(), case.get("ignored")?.as_bool()?));
        }
    }
    Some(tests)
}
