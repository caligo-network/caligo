use crate::report::{Failure, Finding, Outcome, done, finding, say};
use crate::{tables, tools};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

const TABLE: &str = "docs/deps.md";
const POLICY: &str = "deny.toml";
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
const COOLDOWN: i64 = 7;
const WORKSPACES: [(&str, &str); 2] = [
    ("Cargo.toml", "Cargo.lock"),
    ("fuzz/Cargo.toml", "fuzz/Cargo.lock"),
];

const STRICT: [(&str, &[&str]); 4] = [
    ("caligo-crypto", &PARSER_LINTS),
    ("caligo-wire", &PARSER_LINTS),
    ("caligo-proto", &["arithmetic_side_effects"]),
    ("caligo-game", &["arithmetic_side_effects"]),
];
const PARSER_LINTS: [&str; 4] = [
    "indexing_slicing",
    "arithmetic_side_effects",
    "cast_possible_truncation",
    "as_conversions",
];

type Rows = Vec<Vec<String>>;
type Crate = (String, String);

pub fn run(args: &[String]) -> Outcome {
    if !args.is_empty() {
        return Err(Failure::Usage("usage: deps-check".into()));
    }
    let top = tools::top()?;
    let today = tools::today()?;
    let page = tools::read_text(&top, TABLE)?;
    let read = |heading: &str, columns: &[&str]| -> Result<Rows, Failure> {
        tables::table(&page, heading, columns)
            .map_err(|error| Failure::Tool(format!("{TABLE}: {error}")))
    };
    let graph = read(
        "## Crate graph",
        &["Crate", "Normal dependencies", "Development dependencies"],
    )?;
    let locked = read(
        "## Locked crates",
        &["Crate", "Version", "Published", "Locked", "Yanked"],
    )?;
    let hazmat = read(
        "## Hazmat features",
        &["Crate", "Version", "Enabled by", "Reason"],
    )?;
    let exceptions = read(
        "## Policy exceptions",
        &["Kind", "Subject", "Expires", "Reason"],
    )?;
    let mut findings = Vec::new();
    let mut crates = BTreeSet::new();
    let mut edges = BTreeSet::new();
    for (manifest, lock) in WORKSPACES {
        let metadata = tools::metadata(&top, manifest)?;
        findings.extend(sources(&top, lock, &metadata, &mut crates)?);
        edges.extend(members(&metadata).into_iter().flat_map(declared));
        findings.extend(dropped_lints(&top, &metadata)?);
        findings.extend(hazmat_features(manifest, lock, &metadata, &hazmat)?);
    }
    findings.extend(compare_graph(&edges, &graph));
    findings.extend(compare(&crates, &locked));
    findings.extend(locked.iter().flat_map(|row| judge(row, today)));
    findings.extend(policy(&tools::read_toml(&top, POLICY)?, &exceptions, today));
    say(&format!(
        "deps-check: {} locked crates, {} rows, {} exceptions",
        crates.len(),
        locked.len(),
        exceptions.len()
    ))?;
    done(findings)
}

fn cell(row: &[String], column: usize) -> &str {
    row.get(column).map_or("", String::as_str)
}

fn members(metadata: &Value) -> Vec<&Value> {
    let packages = metadata.get("packages").and_then(Value::as_array);
    packages
        .into_iter()
        .flatten()
        .filter(|package| package.get("source").is_some_and(Value::is_null))
        .collect()
}

fn pair(package: &Value) -> Option<Crate> {
    let field = |key: &str| package.get(key)?.as_str().map(str::to_owned);
    Some((field("name")?, field("version")?))
}

fn declared(package: &Value) -> BTreeSet<String> {
    let text = |value: &Value, key: &str| {
        let text = value.get(key).and_then(Value::as_str);
        text.unwrap_or("normal").to_owned()
    };
    let name = text(package, "name");
    let wanted = package.get("dependencies").and_then(Value::as_array);
    let edges = wanted.into_iter().flatten().map(|dependency| {
        let (kind, to) = (text(dependency, "kind"), text(dependency, "name"));
        format!("the {kind} dependency {name} -> {to}")
    });
    edges.chain([format!("the crate {name}")]).collect()
}

fn dropped_lints(top: &Path, metadata: &Value) -> Result<Vec<Finding>, Failure> {
    let mut findings = Vec::new();
    for (name, _) in members(metadata).into_iter().filter_map(pair) {
        let Some((_, lints)) = STRICT.iter().find(|(strict, _)| *strict == name) else {
            continue;
        };
        let manifest = format!("crates/{name}/Cargo.toml");
        let table = tools::read_toml(top, &manifest)?;
        let set = table.get("lints").and_then(|lints| lints.get("clippy"));
        for lint in *lints {
            let level = set.and_then(|set| set.get(lint)?.as_str());
            if !matches!(level, Some("deny" | "forbid")) {
                let why = format!("{name} does not deny clippy::{lint}");
                let fix = format!("write {lint} = \"deny\" under [lints.clippy]");
                findings.push(finding(&manifest, 0, "lint-dropped", why, &fix));
            }
        }
    }
    Ok(findings)
}

fn compare_graph(edges: &BTreeSet<String>, rows: &[Vec<String>]) -> Vec<Finding> {
    let mut listed = BTreeSet::new();
    for row in rows {
        let name = cell(row, 0);
        listed.insert(format!("the crate {name}"));
        for (kind, column) in [("normal", 1), ("dev", 2)] {
            let wanted = cell(row, column).split(", ").filter(|to| *to != "none");
            listed.extend(wanted.map(|to| format!("the {kind} dependency {name} -> {to}")));
        }
    }
    let mut findings = Vec::new();
    for edge in edges.difference(&listed) {
        let why = format!("{edge} is not in the frozen crate graph");
        let fix = "remove it from the manifest; the graph changes only with the plan";
        findings.push(finding(TABLE, 0, "crate-graph", why, fix));
    }
    for edge in listed.difference(edges) {
        let why = format!("{edge} is in the crate graph and in no manifest");
        let fix = "restore it in the manifest, or correct the table";
        findings.push(finding(TABLE, 0, "crate-graph", why, fix));
    }
    findings
}

fn sources(
    top: &Path,
    lock: &str,
    metadata: &Value,
    crates: &mut BTreeSet<Crate>,
) -> Result<Vec<Finding>, Failure> {
    let ours: BTreeSet<Crate> = members(metadata).into_iter().filter_map(pair).collect();
    let table = tools::read_toml(top, lock)?;
    let packages = table
        .get("package")
        .and_then(toml::Value::as_array)
        .filter(|packages| !packages.is_empty())
        .ok_or_else(|| Failure::Tool(format!("{lock} locks nothing")))?;
    let mut findings = Vec::new();
    for package in packages {
        let field = |key: &str| package.get(key).and_then(toml::Value::as_str);
        let (Some(name), Some(version)) = (field("name"), field("version")) else {
            return Err(Failure::Tool(format!(
                "{lock} has a package without a name"
            )));
        };
        let key = (name.to_owned(), version.to_owned());
        let why = match field("source") {
            None if ours.contains(&key) => continue,
            None => format!("{name} {version} has no source and is not ours"),
            Some(CRATES_IO) => {
                crates.insert(key);
                if field("checksum").is_some() {
                    continue;
                }
                format!("{name} {version} has no checksum")
            }
            Some(source) => format!("{name} {version} comes from {source}"),
        };
        let fix = "take the crate from crates.io";
        findings.push(finding(lock, 0, "unknown-source", why, fix));
    }
    Ok(findings)
}

fn compare(crates: &BTreeSet<Crate>, rows: &[Vec<String>]) -> Vec<Finding> {
    let listed: BTreeSet<Crate> = rows
        .iter()
        .map(|row| (cell(row, 0).to_owned(), cell(row, 1).to_owned()))
        .collect();
    let mut findings = Vec::new();
    for (name, version) in crates.difference(&listed) {
        let why = format!("{name} {version} is locked and has no row");
        let fix = "add its row with the dates from the crates.io index";
        findings.push(finding(TABLE, 0, "not-in-table", why, fix));
    }
    for (name, version) in listed.difference(crates) {
        let why = format!("{name} {version} has a row and is not locked");
        findings.push(finding(TABLE, 0, "not-in-table", why, "delete the row"));
    }
    if rows.len() != listed.len() {
        let why = "a crate has two rows";
        findings.push(finding(TABLE, 0, "not-in-table", why, "keep one"));
    }
    findings
}

fn judge(row: &[String], today: i64) -> Vec<Finding> {
    let shown = format!("{} {}", cell(row, 0), cell(row, 1));
    let mut findings = Vec::new();
    let dates = (tools::day(cell(row, 2)), tools::day(cell(row, 3)));
    let why = match dates {
        (Some(_), Some(locked)) if locked > today => Some("was locked in the future"),
        (Some(published), Some(locked)) if locked - published < COOLDOWN => {
            Some("was under 7 days old when it was locked")
        }
        (Some(_), Some(_)) => None,
        _ => Some("has a date that does not parse"),
    };
    if let Some(why) = why {
        let fix = "lock an older version, or correct the dates from the crates.io index";
        let why = format!("{shown} {why}");
        findings.push(finding(TABLE, 0, "too-young", why, fix));
    }
    if cell(row, 4) != "no" {
        let why = format!("{shown} is not recorded as free of a yank");
        findings.push(finding(TABLE, 0, "yanked", why, "lock another version"));
    }
    findings
}

fn hazmat_features(
    manifest: &str,
    lock: &str,
    metadata: &Value,
    rows: &[Vec<String>],
) -> Result<Vec<Finding>, Failure> {
    let has = |features: Option<&Value>| {
        features
            .and_then(Value::as_array)
            .is_some_and(|features| features.iter().any(|feature| feature == "hazmat"))
    };
    let mut findings = Vec::new();
    for package in members(metadata) {
        let wanted = package.get("dependencies").and_then(Value::as_array);
        for dependency in wanted.into_iter().flatten() {
            if has(dependency.get("features")) {
                let name = dependency.get("name").and_then(Value::as_str);
                let ours = package.get("name").and_then(Value::as_str);
                let why = format!(
                    "{} asks for the hazmat feature of {}",
                    ours.unwrap_or("a crate"),
                    name.unwrap_or("a dependency")
                );
                let fix = "use the safe interface of the crate";
                findings.push(finding(manifest, 0, "hazmat", why, fix));
            }
        }
    }
    let nodes = metadata
        .pointer("/resolve/nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| Failure::Tool("cargo metadata resolved nothing".into()))?;
    let enabled: BTreeSet<&str> = nodes
        .iter()
        .filter(|node| has(node.get("features")))
        .filter_map(|node| node.get("id")?.as_str())
        .collect();
    let packages = metadata.get("packages").and_then(Value::as_array);
    for package in packages.into_iter().flatten() {
        let on = package
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| enabled.contains(id));
        let Some((name, version)) = pair(package).filter(|_| on) else {
            continue;
        };
        let known = rows
            .iter()
            .any(|row| cell(row, 0) == name && cell(row, 1) == version && !cell(row, 3).is_empty());
        if !known {
            let why = format!("{name} {version} is built with hazmat and has no row");
            let fix = "turn the feature off, or record who enables it and why in docs/deps.md";
            findings.push(finding(lock, 0, "hazmat", why, fix));
        }
    }
    Ok(findings)
}

fn policy(deny: &toml::Table, rows: &[Vec<String>], today: i64) -> Vec<Finding> {
    let list = |table: &str, key: &str| -> Vec<toml::Value> {
        deny.get(table)
            .and_then(|table| table.get(key))
            .and_then(toml::Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let subject = |value: &toml::Value| -> String {
        ["id", "crate", "name"]
            .iter()
            .find_map(|key| value.get(key))
            .unwrap_or(value)
            .as_str()
            .unwrap_or("an entry without a name")
            .to_owned()
    };
    let written: BTreeSet<Crate> = list("licenses", "exceptions")
        .iter()
        .map(|entry| ("licence".to_owned(), subject(entry)))
        .chain(
            list("advisories", "ignore")
                .iter()
                .map(|entry| ("advisory".to_owned(), subject(entry))),
        )
        .collect();
    let recorded: BTreeSet<Crate> = rows
        .iter()
        .map(|row| (cell(row, 0).to_owned(), cell(row, 1).to_owned()))
        .collect();
    let mut findings: Vec<Finding> = written
        .symmetric_difference(&recorded)
        .map(|(kind, subject)| {
            let why = format!("the {kind} exception {subject} is not in both files");
            let fix = "deny.toml and the Policy exceptions table must hold the same entries";
            finding(POLICY, 0, "exception-not-recorded", why, fix)
        })
        .collect();
    for row in rows {
        let (kind, subject, expires) = (cell(row, 0), cell(row, 1), cell(row, 2));
        let first_party = subject.starts_with("caligo") || subject == "xtask";
        let good = if expires == "never" {
            kind == "licence" && first_party
        } else {
            tools::day(expires).is_some_and(|day| day >= today)
        };
        if !good || cell(row, 3).is_empty() {
            let why = format!("the {kind} exception {subject} is expired, undated or unexplained");
            let fix = "remove the exception, or renew it with a new date and reason";
            findings.push(finding(TABLE, 0, "exception-expired", why, fix));
        }
    }
    findings
}

pub fn fuzz_targets(top: &Path) -> Result<Vec<String>, Failure> {
    let manifest = tools::read_toml(top, "fuzz/Cargo.toml")?;
    let bins = manifest.get("bin").and_then(toml::Value::as_array);
    Ok(bins
        .into_iter()
        .flatten()
        .filter_map(|bin| bin.get("name")?.as_str().map(str::to_owned))
        .collect())
}
