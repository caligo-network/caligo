use crate::report::{Failure, Outcome, done, finding, say};
use crate::{deps_check, tools};
use std::time::{Duration, Instant};

const USAGE: &str = "usage: fuzz-smoke --secs <1 to 3600> <target>...";
const BUILD_SECS: u64 = 900;

pub fn run(args: &[String]) -> Outcome {
    let usage = || Failure::Usage(USAGE.into());
    let [flag, secs, targets @ ..] = args else {
        return Err(usage());
    };
    let secs: u64 = secs.parse().map_err(|_| usage())?;
    if flag != "--secs" || !(1..=3600).contains(&secs) || targets.is_empty() {
        return Err(usage());
    }
    let top = tools::top()?;
    let known = deps_check::fuzz_targets(&top)?;
    if let Some(odd) = targets.iter().find(|target| !known.contains(target)) {
        let shown = known.join(", ");
        return Err(Failure::Usage(format!(
            "no fuzz target {}; there are {shown}",
            odd.escape_debug()
        )));
    }
    let mut findings = Vec::new();
    for target in targets {
        let guard = tools::Guard {
            limit_kib: u64::MAX,
            deadline: Instant::now() + Duration::from_secs(secs + BUILD_SECS),
        };
        let command = tools::command(
            &top,
            "cargo",
            &[
                tools::NIGHTLY,
                "fuzz",
                "run",
                target,
                "--",
                &format!("-max_total_time={secs}"),
                "-print_final_stats=1",
                "-rss_limit_mb=2048",
                "-timeout=10",
            ],
        );
        let Ok(output) = guard.run(command)? else {
            let file = format!("fuzz/fuzz_targets/{target}.rs");
            let why = format!("{target} did not end in time");
            findings.push(finding(&file, 0, "fuzz-timeout", why, "run it by hand"));
            continue;
        };
        let log = String::from_utf8_lossy(&output.stderr);
        let after = |key: &str| {
            log.lines()
                .find_map(|line| line.split_once(key))
                .map(|(_, value)| value.trim().to_owned())
        };
        let runs = after("stat::number_of_executed_units:")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        if output.code == Some(0) && runs > 0 {
            say(&format!("fuzz-smoke: {target}: {runs} runs, no crash"))?;
            continue;
        }
        let artifact = after("Test unit written to ");
        let why = artifact.map_or_else(
            || format!("{target} failed after {runs} runs: {}", output.tail()),
            |path| format!("{target} crashed on {path}: {}", output.tail()),
        );
        let file = format!("fuzz/fuzz_targets/{target}.rs");
        let fix = "fix the cause and keep the input as a regression test";
        findings.push(finding(&file, 0, "fuzz-crash", why, fix));
    }
    done(findings)
}
