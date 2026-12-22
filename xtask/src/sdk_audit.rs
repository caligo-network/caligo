use crate::report::{Failure, Finding, Outcome, done, finding, say};
use crate::{notices, tools};
use std::collections::BTreeSet;
use std::path::Path;

pub const TARGETS: [&str; 3] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-linux-android",
    "x86_64-pc-windows-msvc",
];
const MOST_CRATES: usize = 75;
const SDK: &str = "crates/caligo-ffi/Cargo.toml";
const OWN_LICENCE: &str = "MIT OR Apache-2.0";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub licence: String,
    pub own: bool,
}

pub fn run(args: &[String]) -> Outcome {
    if !args.is_empty() {
        return Err(Failure::Usage("usage: sdk-audit".into()));
    }
    let top = tools::top()?;
    for target in TARGETS {
        let count = foreign(&tree(&top, target)?);
        say(&format!(
            "sdk-audit: {target}: {count} crates of {MOST_CRATES}"
        ))?;
    }
    done(graph(&top)?)?;
    let findings = notices::compare(&top)?;
    done(findings)
}

pub fn tree(top: &Path, target: &str) -> Result<BTreeSet<Package>, Failure> {
    let shown = tools::text(
        top,
        "cargo",
        &[
            "tree",
            "--offline",
            "--locked",
            "-e",
            "normal,build",
            "--target",
            target,
            "-p",
            "caligo-ffi",
            "--prefix",
            "none",
            "--format",
            "{p}|{l}|",
        ],
    )?;
    let packages: Option<BTreeSet<Package>> = shown
        .lines()
        .filter(|line| !line.is_empty())
        .map(package)
        .collect();
    match packages {
        Some(packages) if !packages.is_empty() => Ok(packages),
        _ => Err(Failure::Tool(format!(
            "cargo tree printed something unexpected for {target}"
        ))),
    }
}

fn package(line: &str) -> Option<Package> {
    let mut fields = line.rsplitn(3, '|').skip(1);
    let (licence, shown) = (fields.next()?, fields.next()?);
    let mut words = shown.splitn(3, ' ');
    let name = words.next()?;
    let version = words.next()?.strip_prefix('v')?;
    let from_path = words.next().is_some_and(|rest| rest.contains("(/"));
    Some(Package {
        name: name.to_owned(),
        version: version.to_owned(),
        licence: licence.to_owned(),
        own: from_path && name.starts_with("caligo"),
    })
}

fn foreign(packages: &BTreeSet<Package>) -> usize {
    packages.iter().filter(|package| !package.own).count()
}

pub fn graph(top: &Path) -> Result<Vec<Finding>, Failure> {
    let metadata = tools::metadata(top, "Cargo.toml")?;
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| Failure::Tool("cargo metadata lists no packages".into()))?;
    let linking: BTreeSet<(&str, &str)> = packages
        .iter()
        .filter(|package| {
            package
                .get("links")
                .is_some_and(serde_json::Value::is_string)
        })
        .filter_map(|package| {
            Some((
                package.get("name")?.as_str()?,
                package.get("version")?.as_str()?,
            ))
        })
        .collect();
    let mut findings = Vec::new();
    for target in TARGETS {
        let tree = tree(top, target)?;
        for package in &tree {
            let links = linking.contains(&(package.name.as_str(), package.version.as_str()));
            findings.extend(judge(package, links));
        }
        let count = foreign(&tree);
        if count > MOST_CRATES {
            let why = format!("{count} crates on {target}, and the limit is {MOST_CRATES}");
            let fix = "drop a dependency or a feature";
            findings.push(finding(SDK, 0, "too-many-crates", why, fix));
        }
    }
    findings.sort();
    findings.dedup();
    Ok(findings)
}

fn judge(package: &Package, links: bool) -> Vec<Finding> {
    let shown = format!("{} {}", package.name, package.version);
    let mut findings = Vec::new();
    let mut add = |rule: &str, why: String, fix: &str| {
        findings.push(finding(SDK, 0, rule, why, fix));
    };
    let licence = package.licence.to_ascii_uppercase();
    if package.own {
        if package.licence != OWN_LICENCE {
            let why = format!("{shown} is not {OWN_LICENCE} and the SDK reaches it");
            add(
                "gpl-side-crate",
                why,
                "keep GPL crates out of the SDK graph",
            );
        }
    } else if licence.is_empty() {
        add(
            "licence",
            format!("{shown} states no licence"),
            "use another crate",
        );
    } else if ["GPL", "MPL", "WTFPL"]
        .iter()
        .any(|bad| licence.contains(bad))
    {
        let why = format!("{shown} has the licence {}", package.licence);
        add("licence", why, "use a crate with a permissive licence only");
    }
    if links {
        let why = format!("{shown} links a native library");
        add("native-link", why, "use a pure Rust crate");
    }
    if matches!(package.name.as_str(), "cc" | "cmake" | "bindgen") {
        let why = format!("{shown} brings a C toolchain into the SDK build");
        add("c-toolchain", why, "use a pure Rust crate");
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_lines() {
        let own = package("caligo-wire v0.1.0 (/a|b/caligo-wire)|MIT OR Apache-2.0| (*)");
        assert!(own.is_some_and(|package| package.own && package.licence == "MIT OR Apache-2.0"));
        let macros = package("syn v2.0.1 (proc-macro)|MIT|");
        assert!(macros.is_some_and(|package| !package.own && package.version == "2.0.1"));
        let copy = package("caligo-x v1.0.0|MIT|");
        assert!(copy.is_some_and(|package| !package.own));
        let path = package("cc v1.0.0 (/a/cc)||");
        assert!(path.is_some_and(|package| !package.own && package.licence.is_empty()));
        assert_eq!(package("warning: x"), None);
    }
}
