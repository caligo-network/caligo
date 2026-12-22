use serde::{Deserialize, Serialize};
use std::io::Write;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Finding {
    pub file: String,
    pub line: u32,
    pub rule: String,
    pub why: String,
    pub fix: String,
}

#[derive(Debug)]
pub enum Failure {
    Findings(Vec<Finding>),
    Reported(usize),
    #[allow(dead_code, reason = "sim run returns it when one of its checks fails")]
    Checks(String),
    Usage(String),
    Tool(String),
    NotBuilt {
        command: &'static str,
        owner: &'static str,
    },
}

pub type Outcome = Result<(), Failure>;

pub fn finding(file: &str, line: u32, rule: &str, why: impl Into<String>, fix: &str) -> Finding {
    Finding {
        file: file.to_owned(),
        line,
        rule: rule.to_owned(),
        why: why.into(),
        fix: fix.to_owned(),
    }
}

pub fn done(mut findings: Vec<Finding>) -> Outcome {
    if findings.is_empty() {
        return Ok(());
    }
    findings.sort();
    findings.dedup();
    Err(Failure::Findings(findings))
}

pub fn say(line: &str) -> Outcome {
    writeln!(std::io::stdout().lock(), "{line}")
        .map_err(|error| Failure::Tool(format!("cannot write to stdout: {error}")))
}

pub fn warn(line: &str) {
    writeln!(std::io::stderr().lock(), "{line}").ok();
}

pub fn json(finding: &Finding) -> String {
    serde_json::to_string(finding).unwrap_or_else(|error| format!("unprintable finding: {error}"))
}

pub fn code(failure: &Failure) -> u8 {
    match failure {
        Failure::Checks(_) => 1,
        _ => 2,
    }
}

pub fn text(failure: &Failure) -> String {
    match failure {
        Failure::Findings(findings) => {
            let mut lines: Vec<String> = findings.iter().map(json).collect();
            lines.push(count(findings.len()));
            lines.join("\n")
        }
        Failure::Reported(number) => count(*number),
        Failure::Checks(text) | Failure::Usage(text) | Failure::Tool(text) => text.clone(),
        Failure::NotBuilt { command, owner } => {
            format!("{command}: not built yet, owned by {owner}")
        }
    }
}

fn count(number: usize) -> String {
    let noun = if number == 1 { "finding" } else { "findings" };
    format!("{number} {noun}")
}

pub fn print(failure: &Failure) {
    warn(&text(failure));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_failed_checks_exit_1() {
        assert_eq!(code(&Failure::Checks("always-fails".into())), 1);
        for failure in [
            Failure::Findings(Vec::new()),
            Failure::Reported(1),
            Failure::Usage(String::new()),
            Failure::Tool(String::new()),
            Failure::NotBuilt {
                command: "sim",
                owner: "P2-T5",
            },
        ] {
            assert_eq!(code(&failure), 2);
        }
    }

    #[test]
    fn done_sorts_and_drops_repeats() {
        let one = finding("b", 1, "r", "w", "f");
        let two = finding("a", 1, "r", "w", "f");
        let result = done(vec![one.clone(), two.clone(), one.clone()]);
        assert!(matches!(result, Err(Failure::Findings(list)) if list == [two, one]));
        assert!(done(Vec::new()).is_ok());
    }
}
