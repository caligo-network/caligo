use crate::report::{Failure, Finding, Outcome, done, finding, say};
use crate::tools;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    tamarin: Option<Tamarin>,
    proverif: Option<ProVerif>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tamarin {
    lemmas: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProVerif {
    queries: Vec<String>,
}

pub fn run(args: &[String]) -> Outcome {
    let [model_flag, model, log_flag, log] = args else {
        return Err(usage());
    };
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_';
    if model_flag != "--model" || log_flag != "--log" || !model.bytes().all(plain) {
        return Err(usage());
    }
    let top = tools::top()?;
    let file = format!("models/expected/{model}.toml");
    let expected: Expected = toml::from_str(&tools::read_text(&top, &file)?)
        .map_err(|error| Failure::Tool(format!("{file}: {error}")))?;
    let bytes = tools::read(Path::new("."), log)?;
    let text = String::from_utf8_lossy(&bytes);
    let tamarin = text.contains("summary of summaries:");
    let proverif = text.contains("Verification summary:") || text.contains("RESULT ");
    let (names, results) = match (tamarin, proverif, expected) {
        (
            true,
            false,
            Expected {
                tamarin: Some(list),
                ..
            },
        ) => (list.lemmas, lemmas(&text)),
        (
            false,
            true,
            Expected {
                proverif: Some(list),
                ..
            },
        ) => (list.queries, queries(&text)),
        (true, true, _) | (false, false, _) => {
            return Err(Failure::Tool(format!(
                "{log} is not the output of one run of Tamarin or ProVerif"
            )));
        }
        _ => {
            return Err(Failure::Tool(format!(
                "{file} expects nothing from the tool that wrote {log}"
            )));
        }
    };
    let names: BTreeSet<String> = names.iter().map(|name| collapse(name)).collect();
    if names.is_empty() {
        return Err(Failure::Tool(format!("{file} lists nothing to prove")));
    }
    let mut findings = judge(&file, &names, &results);
    if tamarin && text.contains("wellformedness check") && text.contains("failed!") {
        let why = "Tamarin reports that the model is not well-formed";
        findings.push(finding(log, 0, "not-well-formed", why, "correct the model"));
    }
    say(&format!("models-check: {model}: {} results", results.len()))?;
    done(findings)
}

fn usage() -> Failure {
    Failure::Usage("usage: models-check --model <name> --log <path>".into())
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn lemmas(text: &str) -> Vec<(String, bool)> {
    let summary = text
        .rsplit_once("summary of summaries:")
        .map_or("", |(_, summary)| summary);
    summary
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.trim().split_once(" (")?;
            let (kind, verdict) = rest.split_once("):")?;
            matches!(kind, "all-traces" | "exists-trace")
                .then(|| (name.to_owned(), verdict.trim().starts_with("verified (")))
        })
        .collect()
}

fn queries(text: &str) -> Vec<(String, bool)> {
    let mut results: Vec<(String, bool)> = text
        .lines()
        .filter_map(|line| {
            let result = collapse(line.trim().strip_prefix("RESULT ")?);
            Some(match result.strip_suffix(" is true.") {
                Some(query) => (query.to_owned(), true),
                None => (result, false),
            })
        })
        .collect();
    results.sort();
    results.dedup();
    results
}

fn judge(file: &str, names: &BTreeSet<String>, results: &[(String, bool)]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for name in names {
        let proved = results.iter().any(|(found, good)| found == name && *good);
        if !proved {
            let why = format!("{name} is not proved");
            findings.push(finding(
                file,
                0,
                "not-proved",
                why,
                "correct the model or the protocol",
            ));
        }
    }
    for (name, good) in results {
        if !good {
            let why = format!("the tool did not prove {name}");
            findings.push(finding(
                file,
                0,
                "not-proved",
                why,
                "correct the model or the protocol",
            ));
        }
        if *good && !names.contains(name) {
            let why = format!("{name} was proved and is not expected");
            findings.push(finding(
                file,
                0,
                "not-listed",
                why,
                "add it to the expected file",
            ));
        }
    }
    findings
}
