use crate::privacy_scan::{Denylist, Generic};
use crate::report::{Failure, Outcome, done, say};
use crate::tools;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const TARGET: &str = "docs/design";

pub fn run(args: &[String]) -> Outcome {
    if !args.is_empty() {
        return Err(Failure::Usage("usage: publish-docs".into()));
    }
    let top = tools::top()?;
    let denylist = Denylist::load()?;
    let generic = Generic::load(&top)?;
    let shown = tools::text(
        &top,
        "git",
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let common = PathBuf::from(shown.trim_end_matches('\n'));
    let source = common.parent().unwrap_or(&common).join("design");
    let mut pages = BTreeMap::new();
    let mut findings = Vec::new();
    for name in documents(&source)? {
        if !denylist.hits(name.as_bytes()).is_empty() {
            return Err(Failure::Tool(
                "publish-docs: a file name in design/ matches the private denylist".into(),
            ));
        }
        let path = format!("{TARGET}/{name}");
        let page = denylist.redact(&generic, &path, &tools::read_text(&source, &name)?);
        findings.extend(denylist.findings(&path, page.as_bytes()));
        findings.extend(generic.scan(&path, page.as_bytes()));
        pages.insert(name, page);
    }
    if pages.is_empty() {
        return Err(Failure::Tool(
            "publish-docs: design/ holds no .md file".into(),
        ));
    }
    done(findings)?;
    let target = top.join(TARGET);
    for (name, page) in &pages {
        tools::write(&target.join(name), page.as_bytes())?;
    }
    for name in documents(&target)? {
        if !pages.contains_key(&name) {
            std::fs::remove_file(target.join(&name))
                .map_err(|error| Failure::Tool(format!("cannot remove {name}: {error}")))?;
        }
    }
    say(&format!("publish-docs: {} files in {TARGET}", pages.len()))
}

fn documents(folder: &Path) -> Result<Vec<String>, Failure> {
    let failed = |error: std::io::Error| {
        let shown = folder.display();
        Failure::Tool(format!("cannot read {shown}: {error}"))
    };
    let mut names = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let path = entry.path();
        let document = path.extension().is_some_and(|extension| extension == "md");
        if document && entry.file_type().map_err(failed)?.is_file() {
            let name = entry.file_name().into_string();
            names.push(name.map_err(|_| Failure::Tool("a file name is not UTF-8".into()))?);
        }
    }
    names.sort();
    Ok(names)
}
