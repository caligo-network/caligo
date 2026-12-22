use crate::report::{Failure, Finding, Outcome, finding, json, say, warn};
use crate::{sdk_audit, tools, unsafe_ledger};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

const USAGE: &str = "usage: check-edit [--hook] [--wait] [--max-rss-gib <1 to 64>] [<file>]";
const LARGEST_PAYLOAD: u64 = 16 * 1024 * 1024;
const MOST_SHOWN: usize = 50;
const EDIT_SECS: u64 = 100;
const STOP_SECS: u64 = 150;
const SOURCES: [&str; 7] = ["rs", "cs", "c", "h", "cc", "cpp", "hpp"];
const MANIFESTS: [&str; 3] = ["Cargo.toml", "Cargo.lock", "deny.toml"];

struct Options {
    hook: bool,
    max_rss_gib: u64,
    file: Option<String>,
}

enum Scope {
    Edit(String),
    Stop(Vec<String>),
}

pub fn run(args: &[String]) -> Outcome {
    let options = options(args)?;
    let result = check(&options);
    let findings = match result {
        Ok(findings) => findings,
        Err(Failure::Usage(text)) if !options.hook => return Err(Failure::Usage(text)),
        Err(failure) => broken(failure),
    };
    if findings.is_empty() {
        return if options.hook {
            Ok(())
        } else {
            say("check-edit: nothing found")
        };
    }
    let mut lines: Vec<String> = findings.iter().take(MOST_SHOWN).map(json).collect();
    if findings.len() > MOST_SHOWN {
        lines.push(format!("and {} more", findings.len() - MOST_SHOWN));
    }
    for line in lines {
        if options.hook {
            warn(&line);
        } else {
            say(&line)?;
        }
    }
    Err(Failure::Reported(findings.len()))
}

fn broken(failure: Failure) -> Vec<Finding> {
    match failure {
        Failure::Findings(findings) => findings,
        other => vec![finding(
            "",
            0,
            "checker-error",
            crate::report::text(&other),
            "nothing was checked; repair the cause and edit the file again",
        )],
    }
}

fn options(args: &[String]) -> Result<Options, Failure> {
    let mut options = Options {
        hook: false,
        max_rss_gib: 6,
        file: None,
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--hook" => options.hook = true,
            "--wait" => {}
            "--max-rss-gib" => {
                options.max_rss_gib = rest
                    .next()
                    .and_then(|value| value.parse().ok())
                    .filter(|value| (1..=64).contains(value))
                    .ok_or_else(|| Failure::Usage(USAGE.into()))?;
            }
            file if !file.starts_with('-') && options.file.is_none() => {
                options.file = Some(file.to_owned());
            }
            _ => return Err(Failure::Usage(USAGE.into())),
        }
    }
    if options.hook && options.file.is_some() {
        return Err(Failure::Usage(USAGE.into()));
    }
    Ok(options)
}

fn check(options: &Options) -> Result<Vec<Finding>, Failure> {
    let started = Instant::now();
    let payload = if options.hook { Some(payload()?) } else { None };
    let stop = payload.as_ref().map_or(options.file.is_none(), |payload| {
        payload.hook_event_name != "PostToolUse"
    });
    tools::Guard {
        limit_kib: options.max_rss_gib * 1024 * 1024,
        deadline: started + Duration::from_secs(if stop { STOP_SECS } else { EDIT_SECS }),
    }
    .install()?;
    let top = tools::top()?;
    if stop {
        return check_stop(&top);
    }
    let (cwd, file) = match payload {
        Some(payload) => (
            payload.cwd,
            payload.tool_input.and_then(|input| input.file_path),
        ),
        None => (None, options.file.clone()),
    };
    let file = file.ok_or_else(|| Failure::Usage("the hook names no file".into()))?;
    let cwd = match cwd {
        Some(cwd) => PathBuf::from(cwd),
        None => std::env::current_dir()
            .map_err(|error| Failure::Tool(format!("no current directory: {error}")))?,
    };
    let Some(file) = place(&top, &cwd.join(file))? else {
        return Ok(Vec::new());
    };
    let base = merge_base(&top)?;
    let findings = inspect(&top, &Scope::Edit(file));
    Baseline::at(&top, &base)?.filter(&top, findings)
}

#[derive(Deserialize)]
struct Payload {
    hook_event_name: String,
    cwd: Option<String>,
    tool_input: Option<ToolInput>,
}

#[derive(Deserialize)]
struct ToolInput {
    file_path: Option<String>,
}

fn payload() -> Result<Payload, Failure> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(LARGEST_PAYLOAD + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Failure::Tool(format!("cannot read the hook input: {error}")))?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > LARGEST_PAYLOAD) {
        return Err(Failure::Usage("the hook input is over 16 MiB".into()));
    }
    let payload: Payload = serde_json::from_slice(&bytes)
        .map_err(|error| Failure::Usage(format!("the hook input is not usable: {error}")))?;
    match payload.hook_event_name.as_str() {
        "PostToolUse" | "Stop" | "SubagentStop" => Ok(payload),
        other => Err(Failure::Usage(format!(
            "no check for the hook event {}",
            other.escape_debug()
        ))),
    }
}

fn check_stop(top: &Path) -> Result<Vec<Finding>, Failure> {
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| top.join("target"), PathBuf::from);
    let open = target.join("open-findings.json");
    let unfinished = [finding(
        "",
        0,
        "check-incomplete",
        "the last check of this checkout did not finish",
        "finish the turn again",
    )];
    save(&open, &unfinished)?;
    let result = changed(top).and_then(|(base, files)| {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let findings = inspect(top, &Scope::Stop(files));
        Baseline::at(top, &base)?.filter(top, findings)
    });
    let findings = result.unwrap_or_else(broken);
    if findings.is_empty() {
        std::fs::remove_file(&open)
            .map_err(|error| Failure::Tool(format!("cannot remove {}: {error}", open.display())))?;
    } else {
        save(&open, &findings)?;
    }
    Ok(findings)
}

fn save(path: &Path, findings: &[Finding]) -> Outcome {
    let text = serde_json::to_vec_pretty(findings)
        .map_err(|error| Failure::Tool(format!("cannot write the findings: {error}")))?;
    let draft = path.with_extension("json.new");
    tools::write(&draft, &text)?;
    std::fs::rename(&draft, path)
        .map_err(|error| Failure::Tool(format!("cannot write {}: {error}", path.display())))
}

fn merge_base(top: &Path) -> Result<String, Failure> {
    tools::text(top, "git", &["merge-base", "HEAD", "main"]).map(|id| id.trim().to_owned())
}

fn changed(top: &Path) -> Result<(String, Vec<String>), Failure> {
    let base = merge_base(top)?;
    let tracked = tools::text(
        top,
        "git",
        &["diff", "--name-only", "-z", "--no-renames", &base],
    )?;
    let new = tools::text(
        top,
        "git",
        &["ls-files", "-z", "--others", "--exclude-standard"],
    )?;
    let mut files = tools::names(&tracked);
    files.extend(tools::names(&new));
    files.sort();
    files.dedup();
    files.retain(|file| !file.starts_with("vectors/external/"));
    Ok((base, files))
}

fn resolved(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            plain = std::fs::canonicalize(&plain).unwrap_or(plain);
            plain.pop();
        } else {
            plain.push(part);
        }
    }
    let known = plain
        .ancestors()
        .find_map(|parent| Some((std::fs::canonicalize(parent).ok()?, parent)));
    match known {
        Some((real, parent)) => match plain.strip_prefix(parent) {
            Ok(rest) if rest.as_os_str().is_empty() => real,
            Ok(rest) => real.join(rest),
            Err(_) => plain,
        },
        None => plain,
    }
}

fn is_manifest(file: &str) -> bool {
    MANIFESTS.contains(&file.rsplit('/').next().unwrap_or_default())
}

pub fn is_source(file: &str) -> bool {
    Path::new(file)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| SOURCES.contains(&extension))
}

fn place(top: &Path, path: &Path) -> Result<Option<String>, Failure> {
    let path = resolved(path);
    let shown = path
        .to_str()
        .ok_or_else(|| Failure::Tool("the edited path is not UTF-8".into()))?;
    let real = resolved(top);
    let worktrees = tools::text(top, "git", &["worktree", "list", "--porcelain", "-z"])?;
    let owner = worktrees
        .split('\0')
        .filter_map(|field| field.strip_prefix("worktree "))
        .map(|tree| resolved(Path::new(tree)))
        .chain([real.clone()])
        .filter(|tree| path.starts_with(tree))
        .max_by_key(|tree| tree.components().count());
    if owner.as_ref() == Some(&real) {
        let inside = path.strip_prefix(&real).ok().and_then(Path::to_str);
        let inside = inside.unwrap_or_default().to_owned();
        let ignored = tools::run(top, "git", &["check-ignore", "-q", "--", &inside])?;
        return match ignored.code {
            Some(0) => Ok(None),
            Some(1) if inside.starts_with("vectors/external/") => Ok(None),
            Some(1) => Ok(Some(inside)),
            _ => Err(Failure::Tool(format!(
                "git check-ignore: {}",
                ignored.tail()
            ))),
        };
    }
    let checked = is_source(shown) || is_manifest(shown);
    if checked && (owner.is_some() || looks_like_ours(&real, &path)) {
        return Err(Failure::Findings(vec![finding(
            shown,
            0,
            "outside-checkout",
            format!(
                "the file is not in {}, the checkout this hook checks",
                real.display()
            ),
            "edit the copy inside your own checkout, by its real path",
        )]));
    }
    Ok(None)
}

fn looks_like_ours(top: &Path, path: &Path) -> bool {
    if path.exists() {
        return false;
    }
    let parts: Vec<Component> = path.components().collect();
    (1..parts.len().saturating_sub(1)).any(|from| {
        let tail: PathBuf = parts.iter().skip(from).collect();
        top.join(tail).is_file()
    })
}

fn inspect(top: &Path, scope: &Scope) -> Vec<Finding> {
    let files = match scope {
        Scope::Edit(file) => std::slice::from_ref(file),
        Scope::Stop(files) => files.as_slice(),
    };
    let mut findings = Vec::new();
    let mut add = |result: Result<Vec<Finding>, Failure>| {
        findings.extend(result.unwrap_or_else(broken));
    };
    match units(top, files) {
        Ok(units) => {
            for unit in units {
                add(check_unit(top, &unit, scope));
            }
        }
        Err(failure) => add(Err(failure)),
    }
    add(ast_grep(top, files));
    add(manifests(top, files));
    let touches_unsafe = |file: &String| {
        file == "docs/unsafe-ledger.md"
            || Path::new(file)
                .extension()
                .is_some_and(|extension| extension == "rs")
    };
    if files.iter().any(touches_unsafe) {
        add(unsafe_ledger::audit(top));
    }
    findings.sort();
    findings.dedup();
    findings
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unit {
    root: &'static str,
    selection: Vec<String>,
}

impl Unit {
    pub fn everything(root: &'static str) -> Self {
        let selection: &[&str] = if root.is_empty() {
            &["--workspace", "--all-targets"]
        } else {
            &["--bins"]
        };
        Self {
            root,
            selection: selection.iter().map(|arg| (*arg).to_owned()).collect(),
        }
    }

    fn manifest(&self) -> String {
        format!("{}Cargo.toml", self.root)
    }
}

fn units(top: &Path, files: &[String]) -> Result<BTreeSet<Unit>, Failure> {
    let mut units = BTreeSet::new();
    for file in files {
        let rust = Path::new(file)
            .extension()
            .is_some_and(|extension| extension == "rs");
        let manifest = file == "Cargo.toml" || file.ends_with("/Cargo.toml");
        if file.starts_with("fuzz/") {
            if rust || manifest || file == "fuzz/Cargo.lock" {
                units.insert(fuzz_unit(top, file)?);
            }
            continue;
        }
        if !rust && !manifest {
            continue;
        }
        if let Some(name) = package(top, file)? {
            let selection = ["-p", name.as_str(), "--all-targets"];
            units.insert(Unit {
                root: "",
                selection: selection.map(str::to_owned).to_vec(),
            });
        }
    }
    Ok(units)
}

fn fuzz_unit(top: &Path, file: &str) -> Result<Unit, Failure> {
    let manifest = tools::read_toml(top, "fuzz/Cargo.toml")?;
    let bins = manifest.get("bin").and_then(toml::Value::as_array);
    let bin = bins.into_iter().flatten().find_map(|bin| {
        let path = bin.get("path")?.as_str()?;
        (Some(path) == file.strip_prefix("fuzz/")).then(|| bin.get("name")?.as_str())?
    });
    Ok(match bin {
        Some(name) => Unit {
            root: "fuzz/",
            selection: vec!["--bin".to_owned(), name.to_owned()],
        },
        None => Unit::everything("fuzz/"),
    })
}

fn package(top: &Path, file: &str) -> Result<Option<String>, Failure> {
    for folder in Path::new(file).ancestors().skip(1) {
        let manifest = folder.join("Cargo.toml");
        if !top.join(&manifest).is_file() {
            continue;
        }
        let shown = manifest.to_string_lossy();
        let table = tools::read_toml(top, &shown)?;
        if let Some(name) = table.get("package").and_then(|package| package.get("name")) {
            return Ok(name.as_str().map(str::to_owned));
        }
    }
    Ok(None)
}

struct Diagnosis {
    finding: Finding,
    breaks_build: bool,
}

fn check_unit(top: &Path, unit: &Unit, scope: &Scope) -> Result<Vec<Finding>, Failure> {
    let (diagnoses, trouble) = clippy(top, unit)?;
    let Scope::Edit(file) = scope else {
        return Ok(all_findings(diagnoses, trouble));
    };
    let blocker = diagnoses.first().map(|diagnosis| diagnosis.finding.clone());
    let kept: Vec<Finding> = diagnoses
        .into_iter()
        .filter(|diagnosis| diagnosis.breaks_build || diagnosis.finding.file == *file)
        .map(|diagnosis| diagnosis.finding)
        .collect();
    match (trouble, blocker) {
        (Some(_), Some(blocker)) if kept.is_empty() => Ok(vec![finding(
            &blocker.file,
            blocker.line,
            "check-incomplete",
            format!(
                "{file} was not fully checked, because the build stopped here with {}: {}",
                blocker.rule, blocker.why
            ),
            &blocker.fix,
        )]),
        (Some(trouble), None) => Ok(vec![trouble]),
        _ => Ok(kept),
    }
}

fn all_findings(diagnoses: Vec<Diagnosis>, trouble: Option<Finding>) -> Vec<Finding> {
    if diagnoses.is_empty() {
        return trouble.into_iter().collect();
    }
    diagnoses
        .into_iter()
        .map(|diagnosis| diagnosis.finding)
        .collect()
}

pub fn lint(top: &Path, unit: &Unit) -> Result<Vec<Finding>, Failure> {
    let (diagnoses, trouble) = clippy(top, unit)?;
    Ok(all_findings(diagnoses, trouble))
}

fn clippy_args<'a>(manifest: &'a str, selection: &'a [String]) -> Vec<&'a str> {
    let mut args = vec![
        "clippy",
        "--locked",
        "--offline",
        "--manifest-path",
        manifest,
    ];
    args.extend(selection.iter().map(String::as_str));
    args.extend(["--no-deps", "--message-format=json", "--"]);
    args
}

fn clippy(top: &Path, unit: &Unit) -> Result<(Vec<Diagnosis>, Option<Finding>), Failure> {
    let manifest = unit.manifest();
    let lints = tools::lines(top, "checks/clippy.args")?;
    let mut args = clippy_args(&manifest, &unit.selection);
    args.extend(lints.iter().map(String::as_str));
    let mut command = tools::command(top, "cargo", &args);
    command.env("CLIPPY_CONF_DIR", top.join("checks"));
    let output = tools::run_command(command)?;
    let mut diagnoses = Vec::new();
    let mut finished = false;
    for line in output.stdout.split(|byte| *byte == b'\n') {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        match message.get("reason").and_then(Value::as_str) {
            Some("build-finished") => {
                finished = message.get("success").and_then(Value::as_bool) == Some(true);
            }
            Some("compiler-message") => {
                diagnoses.extend(
                    message
                        .get("message")
                        .and_then(|text| diagnose(top, unit, text)),
                );
            }
            _ => {}
        }
    }
    if output.code == Some(0) && finished {
        return Ok((diagnoses, None));
    }
    let tail = output.tail();
    let trouble = if tail.contains("--locked was passed") || tail.contains("lock file") {
        finding(
            &format!("{}Cargo.lock", unit.root),
            0,
            "stale-lock",
            "the lock file does not match the manifests",
            "run scripts/xc update --workspace, then edit the manifest again",
        )
    } else {
        let why = format!("the crate could not be checked: {tail}");
        finding(&manifest, 0, "check-incomplete", why, "repair the build")
    };
    Ok((diagnoses, Some(trouble)))
}

fn diagnose(top: &Path, unit: &Unit, message: &Value) -> Option<Diagnosis> {
    if message.get("level")?.as_str()? != "error" {
        return None;
    }
    let text = message.get("message")?.as_str()?;
    let code = message.pointer("/code/code").and_then(Value::as_str);
    let spans = message.get("spans")?.as_array()?;
    let main = spans
        .iter()
        .find(|span| span.get("is_primary").and_then(Value::as_bool) == Some(true));
    if main.is_none() && (text.starts_with("aborting due to") || text.starts_with("could not")) {
        return None;
    }
    let (file, line) = main.map_or_else(|| (unit.manifest(), 0), |span| locate(top, unit, span));
    let breaks_build = code.is_none_or(|code| {
        code.strip_prefix('E')
            .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
    });
    let (rule, why) = match code {
        Some(code) if !breaks_build => (code, text.to_owned()),
        Some(code) => ("compile-error", format!("{code}: {text}")),
        None => ("compile-error", text.to_owned()),
    };
    let fix = advice(message).unwrap_or_else(|| "correct the code".to_owned());
    Some(Diagnosis {
        finding: finding(&file, line, rule, why, &fix),
        breaks_build,
    })
}

fn advice(message: &Value) -> Option<String> {
    let children = message.get("children")?.as_array()?;
    let helps = children
        .iter()
        .filter(|child| child.get("level").and_then(Value::as_str) == Some("help"));
    let (text, help) = helps
        .filter_map(|help| Some((help.get("message")?.as_str()?, help)))
        .filter(|(text, _)| !text.starts_with("to override"))
        .min_by_key(|(text, _)| text.starts_with("for further information"))?;
    let better = help
        .get("spans")
        .and_then(Value::as_array)
        .and_then(|spans| spans.first()?.get("suggested_replacement")?.as_str());
    Some(match better {
        Some(better) if !better.is_empty() => format!("{text}: {better}"),
        _ => text.to_owned(),
    })
}

fn locate(top: &Path, unit: &Unit, span: &Value) -> (String, u32) {
    let mut span = span;
    while let Some(outer) = span.pointer("/expansion/span") {
        span = outer;
    }
    let name = span
        .get("file_name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let line = span
        .get("line_start")
        .and_then(Value::as_u64)
        .and_then(|line| u32::try_from(line).ok())
        .unwrap_or(0);
    let mut plain = PathBuf::new();
    for part in top.join(unit.root).join(name).components() {
        if part == Component::ParentDir {
            plain.pop();
        } else {
            plain.push(part);
        }
    }
    let inside = plain.strip_prefix(top).unwrap_or(&plain);
    (inside.to_string_lossy().into_owned(), line)
}

fn ast_grep(top: &Path, files: &[String]) -> Result<Vec<Finding>, Failure> {
    let present: Vec<String> = files
        .iter()
        .filter(|file| is_source(file) && top.join(file).is_file())
        .cloned()
        .collect();
    if present.is_empty() {
        return Ok(Vec::new());
    }
    scan_rules(top, &present)
}

pub fn scan_rules(top: &Path, paths: &[String]) -> Result<Vec<Finding>, Failure> {
    let mut args = vec!["scan", "-c", "checks/sgconfig.yml", "--json=stream"];
    let paths: Vec<String> = paths.iter().map(|path| format!("./{path}")).collect();
    args.extend(paths.iter().map(String::as_str));
    let output = tools::run(top, "ast-grep", &args)?;
    if !matches!(output.code, Some(0 | 1)) {
        return Err(Failure::Tool(format!("ast-grep failed: {}", output.tail())));
    }
    let mut findings = Vec::new();
    for line in output.stdout.split(|byte| *byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let found: Value = serde_json::from_slice(line)
            .map_err(|error| Failure::Tool(format!("ast-grep printed bad JSON: {error}")))?;
        let text = |key: &str| found.get(key).and_then(Value::as_str).unwrap_or_default();
        let line = found
            .pointer("/range/start/line")
            .and_then(Value::as_u64)
            .and_then(|line| u32::try_from(line).ok())
            .unwrap_or(0);
        findings.push(finding(
            text("file").trim_start_matches("./"),
            line.saturating_add(1),
            text("ruleId"),
            text("message"),
            text("note"),
        ));
    }
    if output.code == Some(1) && findings.is_empty() {
        return Err(Failure::Tool(format!("ast-grep failed: {}", output.tail())));
    }
    Ok(findings)
}

fn manifests(top: &Path, files: &[String]) -> Result<Vec<Finding>, Failure> {
    let touched: Vec<&String> = files.iter().filter(|file| is_manifest(file)).collect();
    let policy = touched.iter().any(|file| *file == "deny.toml");
    let fuzz = touched.iter().any(|file| file.starts_with("fuzz/"));
    let root = touched.iter().any(|file| !file.starts_with("fuzz/"));
    let mut findings = Vec::new();
    if root {
        findings.extend(deny(top, "Cargo.toml")?);
        findings.extend(sdk_audit::graph(top)?);
    }
    if fuzz || policy {
        findings.extend(deny(top, "fuzz/Cargo.toml")?);
    }
    Ok(findings)
}

pub fn deny(top: &Path, manifest: &str) -> Result<Vec<Finding>, Failure> {
    let args = [
        "deny",
        "--offline",
        "--locked",
        "--format",
        "json",
        "--manifest-path",
        manifest,
        "--config",
        "deny.toml",
        "check",
    ];
    let output = tools::run(top, "cargo", &args)?;
    let mut findings = Vec::new();
    let mut complete = false;
    for line in output.stderr.split(|byte| *byte == b'\n') {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let fields = message.get("fields");
        let field = |key: &str| fields.and_then(|fields| fields.get(key)?.as_str());
        complete |= message.get("type").and_then(Value::as_str) == Some("summary");
        if field("severity") != Some("error") {
            continue;
        }
        let krate = fields.and_then(|fields| fields.pointer("/graphs/0/Krate"));
        let part = |key: &str| krate.and_then(|krate| krate.get(key)?.as_str());
        let shown = match (part("name"), part("version")) {
            (Some(name), Some(version)) => format!("{name} {version}: "),
            _ => String::new(),
        };
        let why = format!(
            "{shown}{}",
            field("message").unwrap_or("refused by cargo-deny")
        );
        let rule = format!("deny::{}", field("code").unwrap_or("error"));
        let fix = "remove the crate, or record a dated exception in deny.toml and docs/deps.md";
        findings.push(finding(manifest, 0, &rule, why, fix));
    }
    if findings.is_empty() && (output.code != Some(0) || !complete) {
        return Err(Failure::Tool(format!(
            "cargo deny failed: {}",
            output.tail()
        )));
    }
    Ok(findings)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Accepted {
    rule: String,
    file: String,
    blob: String,
}

pub struct Baseline(Vec<Accepted>);

impl Baseline {
    fn at(top: &Path, base: &str) -> Result<Self, Failure> {
        let file = "checks/baseline.json";
        if tools::text(top, "git", &["ls-tree", "-z", base, "--", file])?.is_empty() {
            return Ok(Self(Vec::new()));
        }
        Self::parse(&tools::text(
            top,
            "git",
            &["show", &format!("{base}:{file}")],
        )?)
    }

    pub fn here(top: &Path) -> Result<Self, Failure> {
        Self::parse(&tools::read_text(top, "checks/baseline.json")?)
    }

    fn parse(text: &str) -> Result<Self, Failure> {
        serde_json::from_str(text)
            .map(Self)
            .map_err(|error| Failure::Tool(format!("checks/baseline.json: {error}")))
    }

    pub fn filter(&self, top: &Path, findings: Vec<Finding>) -> Result<Vec<Finding>, Failure> {
        let mut kept = Vec::new();
        for found in findings {
            let entry = self
                .0
                .iter()
                .find(|entry| entry.rule == found.rule && entry.file == found.file);
            let accepted = match entry {
                Some(entry) => {
                    let id = tools::text(top, "git", &["hash-object", "--", &entry.file])?;
                    id.trim() == entry.blob
                }
                None => false,
            };
            if !accepted {
                kept.push(found);
            }
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readme_gives_the_clippy_command() {
        let selection = ["-p", "<crate>", "--all-targets"].map(str::to_owned);
        let args = clippy_args("Cargo.toml", &selection).join(" ");
        let shown = args.replacen(" --locked", "", 1);
        let line = format!("\nscripts/xc {shown} $(cat checks/clippy.args)\n");
        assert!(
            include_str!("../../checks/README.md").contains(&line),
            "{line}"
        );
    }
}
