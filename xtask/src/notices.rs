use crate::report::{Failure, Finding, Outcome, done, finding, say};
use crate::sdk_audit::{self, TARGETS};
use crate::tools;
use std::collections::BTreeSet;
use std::path::Path;

const OUTPUT: &str = "bindings/unity/network.caligo.sdk/THIRD-PARTY-NOTICES.txt";
const NOTICE: &str = "NOTICE";
const HEAD: &str = "Third-party notices for the Caligo SDK

One section per platform lists every third-party crate that the library links or that its build uses, with the licence text.
";
const KEYS: [&str; 7] = [
    "File",
    "Origin",
    "Source",
    "Revision",
    "Licence",
    "Copyright",
    "Changes",
];

pub fn run(args: &[String]) -> Outcome {
    let top = tools::top()?;
    let mut findings = match args {
        [] => {
            tools::write(&top.join(OUTPUT), render(&top)?.as_bytes())?;
            say(&format!("notices: wrote {OUTPUT}"))?;
            Vec::new()
        }
        [flag] if flag == "--check" => compare(&top)?,
        _ => return Err(Failure::Usage("usage: notices [--check]".into())),
    };
    let blocks = check_notice(&top)?;
    findings.extend(blocks.1);
    say(&format!("notices: {} files in {NOTICE}", blocks.0))?;
    done(findings)
}

pub fn compare(top: &Path) -> Result<Vec<Finding>, Failure> {
    let committed = tools::read_text(top, OUTPUT)?;
    if committed == render(top)? {
        return Ok(Vec::new());
    }
    Ok(vec![finding(
        OUTPUT,
        0,
        "stale-notices",
        "the notices do not match the SDK crate graph",
        "run scripts/xc xtask notices",
    )])
}

pub fn render(top: &Path) -> Result<String, Failure> {
    let mut page = HEAD.to_owned();
    for target in TARGETS {
        let shown = tools::text(
            top,
            "cargo",
            &[
                "about",
                "generate",
                "--offline",
                "--locked",
                "--fail",
                "-m",
                "crates/caligo-ffi/Cargo.toml",
                "-c",
                "about.toml",
                "--target",
                target,
                "about.hbs",
            ],
        )?;
        page.push_str("\n################ ");
        page.push_str(target);
        page.push('\n');
        page.push_str(&section(top, target, &shown.replace("\r\n", "\n"))?);
    }
    Ok(page)
}

fn section(top: &Path, target: &str, shown: &str) -> Result<String, Failure> {
    let bad = |why: &str| Failure::Tool(format!("cargo about for {target}: {why}"));
    let tree = sdk_audit::tree(top, target)?;
    let names = |own: bool| -> BTreeSet<String> {
        tree.iter()
            .filter(|package| package.own == own)
            .map(|package| format!("{} {}", package.name, package.version))
            .collect()
    };
    let (own, foreign) = (names(true), names(false));
    let mut covered = BTreeSet::new();
    let mut section = String::new();
    for block in format!("\n{shown}").split("\n======== ").skip(1) {
        let (licence, rest) = block
            .split_once('\n')
            .ok_or_else(|| bad("a block without crates"))?;
        let mut users = Vec::new();
        let mut text = rest;
        while let Some(line) = text.strip_prefix("-------- ") {
            let (user, after) = line.split_once('\n').unwrap_or((line, ""));
            users.push(user.to_owned());
            text = after;
        }
        if users.is_empty() {
            return Err(bad("a block without crates"));
        }
        users.retain(|user| !own.contains(user));
        if users.is_empty() {
            continue;
        }
        let text = text.trim_matches('\n');
        if text.is_empty() || text.contains("<year>") || text.contains("<copyright holders>") {
            let shown = users.join(", ");
            return Err(bad(&format!("no real licence text for {shown}")));
        }
        section.push_str("\n======== ");
        section.push_str(licence);
        for user in users {
            section.push_str("\n-------- ");
            section.push_str(&user);
            covered.insert(user);
        }
        section.push_str("\n\n");
        section.push_str(text);
        section.push('\n');
    }
    if covered != foreign {
        let odd: Vec<&String> = covered.symmetric_difference(&foreign).collect();
        return Err(bad(&format!("its crates differ from cargo tree: {odd:?}")));
    }
    Ok(section)
}

pub fn licensed_files(top: &Path) -> Result<Vec<String>, Failure> {
    Ok(blocks(&tools::read_text(top, NOTICE)?)
        .into_iter()
        .filter_map(|(_, fields)| {
            let (_, value) = fields.into_iter().find(|(key, _)| key == "File")?;
            Some(value)
        })
        .collect())
}

type Fields = Vec<(String, String)>;

fn blocks(notice: &str) -> Vec<(u32, Fields)> {
    let mut blocks: Vec<(u32, Fields)> = Vec::new();
    let mut open = false;
    let mut header = true;
    for (number, line) in (1u32..).zip(notice.lines()) {
        if line.trim().is_empty() {
            header = header && number == 1;
            open = false;
            continue;
        }
        if header {
            continue;
        }
        let (key, value) = line.split_once(':').unwrap_or((line, ""));
        let field = (key.trim().to_owned(), value.trim().to_owned());
        match blocks.last_mut() {
            Some((_, fields)) if open => fields.push(field),
            _ => blocks.push((number, vec![field])),
        }
        open = true;
    }
    blocks
}

pub fn check_notice(top: &Path) -> Result<(usize, Vec<Finding>), Failure> {
    let notice = tools::read_text(top, NOTICE)?;
    if notice.trim().is_empty() {
        return Err(Failure::Tool(format!("{NOTICE} is empty")));
    }
    let files: BTreeSet<String> = tools::everything(top)?.into_iter().collect();
    let blocks = blocks(&notice);
    let mut seen = BTreeSet::new();
    let mut findings = Vec::new();
    for (line, fields) in &blocks {
        let mut add = |why: String, fix: &str| {
            findings.push(finding(NOTICE, *line, "notice-block", why, fix));
        };
        for (key, value) in fields {
            if !KEYS.contains(&key.as_str()) {
                add(
                    format!("the key {key} is unknown"),
                    "use the keys of xtask/README.md",
                );
            } else if value.is_empty() {
                add(format!("{key} is empty"), "fill it in");
            }
        }
        for wanted in KEYS {
            let count = fields.iter().filter(|(name, _)| name == wanted).count();
            if count != 1 {
                add(format!("{wanted} appears {count} times"), "give it once");
            }
        }
        let value = |wanted: &str| {
            fields
                .iter()
                .find(|(name, _)| name == wanted)
                .map_or("", |(_, value)| value.as_str())
        };
        let file = value("File");
        if !files.contains(file) {
            add(format!("{file} is not in the repository"), "correct File");
        }
        if !seen.insert(file) {
            add(format!("{file} has two blocks"), "merge them");
        }
        if !value("Origin").starts_with("https://") {
            add(
                "Origin is not an https URL".into(),
                "give the source repository",
            );
        }
        let revision = value("Revision");
        if revision.len() != 40 || !revision.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            add(
                "Revision is not 40 hex digits".into(),
                "give the full commit id",
            );
        }
    }
    Ok((blocks.len(), findings))
}
