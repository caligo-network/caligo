use crate::check_edit::{self, Baseline, Unit};
use crate::report::{Failure, Finding, Outcome, done, finding, print, say};
use crate::{comment_scan, deps_check, fuzz_smoke, notices, privacy_scan, sdk_audit};
use crate::{tools, unsafe_ledger};
use std::path::Path;

type Step = (&'static str, fn(&Path) -> Outcome);

const STEPS: [Step; 13] = [
    ("fmt", fmt),
    ("clippy", clippy),
    ("nextest", nextest),
    ("deny", deny),
    ("ast-grep", ast_grep),
    ("sdk-audit", |_| sdk_audit::run(&[])),
    ("unsafe-ledger", |_| unsafe_ledger::run(&[])),
    ("comment-scan", |_| comment_scan::run(&[".".to_owned()])),
    ("deps-check", |_| deps_check::run(&[])),
    ("privacy-scan", |_| privacy_scan::run(&[])),
    ("notices", |top| done(notices::check_notice(top)?.1)),
    ("fuzz-smoke", |_| {
        fuzz_smoke::run(&["--secs", "60", "cell", "relay_msg"].map(str::to_owned))
    }),
    ("miri", miri),
];

pub fn run(args: &[String]) -> Outcome {
    let merge = match args {
        [] => false,
        [flag] if flag == "--merge" => true,
        _ => return Err(Failure::Usage("usage: ci [--merge]".into())),
    };
    let steps: Vec<Step> = STEPS
        .into_iter()
        .filter(|(name, _)| merge || *name != "miri")
        .collect();
    run_all(&tools::top()?, &steps)
}

fn run_all(top: &Path, steps: &[Step]) -> Outcome {
    let mut table = Vec::new();
    let mut red = Vec::new();
    for (name, step) in steps {
        say(&format!("ci: {name}"))?;
        let result = step(top);
        let verdict = if result.is_ok() { "pass" } else { "FAIL" };
        table.push(format!("ci: {verdict} {name}"));
        if let Err(failure) = result {
            print(&failure);
            red.push(*name);
        }
    }
    say(&table.join("\n"))?;
    if red.is_empty() {
        return Ok(());
    }
    Err(Failure::Tool(format!("ci: red: {}", red.join(", "))))
}

fn judged(top: &Path, findings: Vec<Finding>) -> Outcome {
    done(Baseline::here(top)?.filter(top, findings)?)
}

fn fmt(top: &Path) -> Outcome {
    let mut findings = Vec::new();
    for select in [&["--all"][..], &["--manifest-path", "fuzz/Cargo.toml"]] {
        let args = [&["fmt"], select, &["--", "--check", "-l"]].concat();
        let output = tools::run(top, "cargo", &args)?;
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        let files: Vec<&str> = shown.lines().filter(|line| !line.is_empty()).collect();
        let broken = String::from_utf8_lossy(&output.stderr)
            .lines()
            .any(|line| line.starts_with("error"));
        if output.code != Some(0) && (files.is_empty() || broken) {
            return Err(Failure::Tool(format!(
                "cargo fmt failed: {}",
                output.tail()
            )));
        }
        findings.extend(files.into_iter().map(|file| {
            let inside = Path::new(file).strip_prefix(top).unwrap_or(Path::new(file));
            let why = "the file is not formatted";
            finding(
                &inside.to_string_lossy(),
                0,
                "fmt",
                why,
                "run scripts/xc fmt",
            )
        }));
    }
    judged(top, findings)
}

fn clippy(top: &Path) -> Outcome {
    let mut findings = check_edit::lint(top, &Unit::everything(""))?;
    findings.extend(check_edit::lint(top, &Unit::everything("fuzz/"))?);
    judged(top, findings)
}

fn nextest(top: &Path) -> Outcome {
    tools::stream(
        top,
        "cargo",
        &["nextest", "run", "--workspace", "--offline", "--locked"],
    )
}

fn deny(top: &Path) -> Outcome {
    let mut findings = check_edit::deny(top, "Cargo.toml")?;
    findings.extend(check_edit::deny(top, "fuzz/Cargo.toml")?);
    done(findings)
}

fn ast_grep(top: &Path) -> Outcome {
    let mut files = tools::everything(top)?;
    files.retain(|file| check_edit::is_source(file) && !file.starts_with("vectors/external/"));
    if files.is_empty() {
        return Err(Failure::Tool("there is no source file to scan".into()));
    }
    say(&format!("ast-grep: {} files", files.len()))?;
    judged(top, check_edit::scan_rules(top, &files)?)
}

fn miri(top: &Path) -> Outcome {
    let test = [tools::NIGHTLY, "miri", "test", "--offline", "--locked"];
    tools::stream(top, "cargo", &[&test[..], &["-p", "caligo-wire"]].concat())?;
    let events = ["--", "-Zunstable-options", "--format=json"];
    let args = [&test[..], &["-p", "caligo-ffi"], &events].concat();
    let output = tools::run(top, "cargo", &args)?;
    if output.code != Some(0) {
        return Err(Failure::Tool(format!(
            "Miri failed on caligo-ffi:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    unsafe_ledger::compare_run(top, &output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_red_step_makes_ci_red() {
        const GREEN: Step = ("green", |_| Ok(()));
        const RED: Step = ("red", |_| Err(Failure::Tool("planted".into())));
        let top = Path::new(".");
        assert!(run_all(top, &[GREEN, GREEN]).is_ok());
        for steps in [
            [RED, GREEN, GREEN],
            [GREEN, RED, GREEN],
            [GREEN, GREEN, RED],
        ] {
            let result = run_all(top, &steps);
            assert!(matches!(result, Err(Failure::Tool(why)) if why == "ci: red: red"));
        }
    }
}
