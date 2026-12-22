use crate::report::{Failure, Finding, Outcome, done, finding, say};
use crate::tools;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const USAGE: &str = "usage: privacy-scan [--outgoing [<commit or tag>]]";
const TOPOLOGIES: &str = "crates/caligo-sim/topologies/";
const LARGEST_INPUT: u64 = 1024 * 1024;
const RANGE_EDGES: [[u32; 4]; 6] = [
    [10, 0, 0, 0],
    [10, 255, 255, 255],
    [172, 16, 0, 0],
    [172, 31, 255, 255],
    [192, 168, 0, 0],
    [192, 168, 255, 255],
];
const RESERVED_DOMAINS: [&str; 4] = ["example.com", "example.net", "example.org", "example"];
const RESERVED_ENDINGS: [&str; 8] = [
    ".example", ".test", ".invalid", ".service", ".socket", ".timer", ".target", ".mount",
];

pub fn run(args: &[String]) -> Outcome {
    match args {
        [] => scan_checkout(),
        [flag] if flag == "--outgoing" => scan_outgoing(None),
        [flag, revision] if flag == "--outgoing" && !revision.starts_with('-') => {
            scan_outgoing(Some(revision))
        }
        _ => Err(Failure::Usage(USAGE.into())),
    }
}

pub struct Generic {
    allowlist: BTreeSet<String>,
    identities: BTreeSet<String>,
}

impl Generic {
    pub fn load(top: &Path) -> Result<Self, Failure> {
        let load = |file: &str| tools::lines(top, file).map(|lines| lines.into_iter().collect());
        Ok(Self {
            allowlist: load("checks/publish-allowlist.txt")?,
            identities: load("checks/identity.txt")?,
        })
    }

    pub fn scan(&self, path: &str, bytes: &[u8]) -> Vec<Finding> {
        let mut findings: Vec<Finding> = self
            .spans(path, bytes)
            .into_iter()
            .map(|(rule, span)| {
                let (why, fix) = explain(rule);
                finding(path, line_of(bytes, span.start), rule, why, fix)
            })
            .collect();
        let first = path.split('/').next().unwrap_or_default();
        if !self.allowlist.contains(first) {
            let why = "the path is not on the publish allowlist";
            let fix =
                "keep the file out of git, or add its top folder to checks/publish-allowlist.txt";
            findings.push(finding(path, 0, "not-in-allowlist", why, fix));
        }
        findings
    }

    pub fn spans(&self, path: &str, bytes: &[u8]) -> Vec<(&'static str, Range<usize>)> {
        let mut spans = Vec::new();
        let mut add = |rule, found: Vec<Range<usize>>| {
            spans.extend(found.into_iter().map(|span| (rule, span)));
        };
        if !path.starts_with(TOPOLOGIES) {
            add("private-address", private_addresses(bytes));
        }
        if !carries_foreign_names(path) {
            add("email", self.emails(bytes));
        }
        if path.starts_with("docs/") || path.starts_with("design/") {
            add("home-path", home_paths(bytes));
        }
        if has_extension(path, "asset") || has_extension(path, "json") {
            add("unity-cloud-id", unity_ids(bytes));
        }
        spans
    }

    fn emails(&self, bytes: &[u8]) -> Vec<Range<usize>> {
        let ends = |place: usize, good: fn(u8) -> bool| {
            let rest = bytes.get(place..).unwrap_or_default();
            place + rest.iter().take_while(|byte| good(**byte)).count()
        };
        let mut found = Vec::new();
        for (at, _) in bytes.iter().enumerate().filter(|(_, byte)| **byte == b'@') {
            let before = bytes.get(..at).unwrap_or_default();
            let local = before
                .iter()
                .rev()
                .take_while(|byte| in_local(**byte))
                .count();
            let start = at - local;
            let mut end = ends(at + 1, in_domain);
            while end > at + 1 && bytes.get(end - 1).is_some_and(|byte| b".-".contains(byte)) {
                end -= 1;
            }
            let text = |from: usize, to: usize| {
                String::from_utf8_lossy(bytes.get(from..to).unwrap_or_default()).into_owned()
            };
            let (name, domain) = (text(start, at), text(at + 1, end));
            let known = self
                .identities
                .iter()
                .any(|identity| identity.ends_with(&format!("<{name}@{domain}>")));
            if !known && is_address(&name, &domain.to_ascii_lowercase()) {
                found.push(start..end);
            }
        }
        found
    }
}

fn explain(rule: &str) -> (&'static str, &'static str) {
    match rule {
        "private-address" => (
            "a private network address",
            "use a documentation address such as 192.0.2.1",
        ),
        "email" => (
            "an email address",
            "remove it, or use a name under example.org",
        ),
        "home-path" => (
            "a path in somebody's home folder",
            "write the path from $HOME",
        ),
        _ => ("a Unity cloud id", "empty the field"),
    }
}

fn has_extension(path: &str, wanted: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
}

fn carries_foreign_names(path: &str) -> bool {
    path.starts_with("vectors/external/")
        || path.starts_with("LICENSE-")
        || matches!(path, "docs/vendor.sha256" | "NOTICE")
        || path.ends_with("/THIRD-PARTY-NOTICES.txt")
}

fn line_of(bytes: &[u8], place: usize) -> u32 {
    let before = bytes.get(..place).unwrap_or_default();
    let breaks = before.iter().filter(|byte| **byte == b'\n').count();
    u32::try_from(breaks).unwrap_or(u32::MAX).saturating_add(1)
}

fn in_local(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"._%+-".contains(&byte)
}

fn in_domain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b".-".contains(&byte)
}

fn is_address(name: &str, domain: &str) -> bool {
    let Some((host, last)) = domain.rsplit_once('.') else {
        return false;
    };
    let reserved = RESERVED_DOMAINS
        .iter()
        .any(|known| domain == *known || domain.ends_with(&format!(".{known}")))
        || RESERVED_ENDINGS
            .iter()
            .any(|ending| domain.ends_with(ending));
    !name.is_empty()
        && name != "git"
        && !host.is_empty()
        && last.len() >= 2
        && last.bytes().all(|byte| byte.is_ascii_alphabetic())
        && !reserved
}

fn private_addresses(bytes: &[u8]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let run: String = bytes
            .iter()
            .skip(at)
            .map(|byte| char::from(*byte))
            .take_while(|letter| letter.is_ascii_digit() || *letter == '.')
            .collect();
        let mut start = at;
        for piece in run.split("..") {
            let lead = piece.len() - piece.trim_start_matches('.').len();
            let number = piece.trim_matches('.');
            if is_private(number) {
                found.push(start + lead..start + lead + number.len());
            }
            start += piece.len() + 2;
        }
        at += run.len().max(1);
    }
    found
}

fn is_private(text: &str) -> bool {
    let parts: Option<Vec<u32>> = text
        .split('.')
        .map(|part| (part.len() <= 3).then(|| part.parse().ok()).flatten())
        .collect();
    let Some(Ok(quad)) = parts.map(<[u32; 4]>::try_from) else {
        return false;
    };
    let inside = matches!(quad, [10, ..] | [172, 16..=31, ..] | [192, 168, ..]);
    inside && quad.iter().all(|part| *part <= 255) && !RANGE_EDGES.contains(&quad)
}

fn home_paths(bytes: &[u8]) -> Vec<Range<usize>> {
    occurrences(bytes, b"/home/")
        .into_iter()
        .filter_map(|start| {
            let name = bytes.get(start + 6..).unwrap_or_default();
            let length = name.iter().take_while(|byte| in_local(**byte)).count();
            (length > 0).then_some(start..start + 6 + length)
        })
        .collect()
}

fn unity_ids(bytes: &[u8]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    for key in [&b"organizationId"[..], b"cloudProjectId"] {
        for start in occurrences(bytes, key) {
            let from = start + key.len();
            let rest = bytes.get(from..).unwrap_or_default();
            let line = rest.split(|byte| b"\n,}".contains(byte)).next();
            let value = line.unwrap_or_default();
            let blank = value.iter().all(|byte| b"\": \t\r".contains(byte));
            if !blank && value.contains(&b':') {
                found.push(start..from + value.len());
            }
        }
    }
    found
}

fn occurrences(bytes: &[u8], needle: &[u8]) -> Vec<usize> {
    let Some(first) = needle.first() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(rest) = bytes.get(at..) {
        let Some(next) = rest.iter().position(|byte| byte == first) else {
            break;
        };
        at += next;
        if bytes.get(at..).is_some_and(|rest| rest.starts_with(needle)) {
            found.push(at);
        }
        at += 1;
    }
    found
}

pub struct Hit {
    pub line: u32,
    pub entry: usize,
}

pub struct Denylist {
    entries: Vec<(usize, Vec<u8>)>,
}

impl Denylist {
    pub fn load() -> Result<Self, Failure> {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let path = home.join(".config/caligo/denylist");
        let text = std::fs::read_to_string(path).map_err(|error| {
            let kind = error.kind();
            Failure::Tool(format!("the private denylist cannot be read: {kind}"))
        })?;
        let entries: Vec<(usize, Vec<u8>)> = (1..)
            .zip(text.lines())
            .map(|(number, line)| (number, line.trim().to_ascii_lowercase().into_bytes()))
            .filter(|(_, entry)| !entry.is_empty())
            .collect();
        if entries.is_empty() {
            return Err(Failure::Tool("the private denylist is empty".into()));
        }
        Ok(Self { entries })
    }

    fn spans(&self, bytes: &[u8]) -> Vec<(usize, Range<usize>)> {
        let lower = bytes.to_ascii_lowercase();
        self.entries
            .iter()
            .flat_map(|(number, entry)| {
                occurrences(&lower, entry)
                    .into_iter()
                    .map(|start| (*number, start..start + entry.len()))
            })
            .collect()
    }

    pub fn hits(&self, bytes: &[u8]) -> Vec<Hit> {
        self.spans(bytes)
            .into_iter()
            .map(|(entry, span)| Hit {
                line: line_of(bytes, span.start),
                entry,
            })
            .collect()
    }

    pub fn redact(&self, generic: &Generic, path: &str, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut spans: Vec<Range<usize>> = self
            .spans(bytes)
            .into_iter()
            .map(|(_, span)| span)
            .chain(generic.spans(path, bytes).into_iter().map(|(_, span)| span))
            .collect();
        spans.sort_by_key(|span| (span.start, span.end));
        let mut merged: Vec<Range<usize>> = Vec::new();
        for span in spans {
            match merged.last_mut() {
                Some(last) if span.start < last.end => last.end = last.end.max(span.end),
                _ => merged.push(span),
            }
        }
        let mut clean = Vec::new();
        let mut at = 0;
        for span in merged {
            clean.extend_from_slice(bytes.get(at..span.start).unwrap_or_default());
            clean.extend_from_slice(b"[private]");
            at = span.end;
        }
        clean.extend_from_slice(bytes.get(at..).unwrap_or_default());
        String::from_utf8_lossy(&clean).into_owned()
    }

    pub fn findings(&self, label: &str, bytes: &[u8]) -> Vec<Finding> {
        self.hits(bytes)
            .into_iter()
            .map(|hit| {
                let why = format!("matches line {} of the private denylist", hit.entry);
                finding(
                    label,
                    hit.line,
                    "denylist",
                    why,
                    "remove it from every outgoing commit",
                )
            })
            .collect()
    }
}

fn scan_checkout() -> Outcome {
    let top = tools::top()?;
    let generic = Generic::load(&top)?;
    let files = tools::everything(&top)?;
    let mut findings = Vec::new();
    for file in &files {
        if tools::too_large(&top, file) {
            findings.push(finding(
                file,
                0,
                "too-large",
                "the file is over 64 MiB",
                "split it",
            ));
            continue;
        }
        findings.extend(generic.scan(file, &tools::read(&top, file)?));
    }
    say(&format!("privacy-scan: {} files read", files.len()))?;
    done(findings)
}

struct Outgoing {
    tips: Vec<String>,
    published: Vec<String>,
    names: Vec<String>,
}

fn scan_outgoing(revision: Option<&String>) -> Outcome {
    let denylist = Denylist::load()?;
    let top = tools::top()?;
    let generic = Generic::load(&top)?;
    let range = match revision {
        Some(revision) => Outgoing {
            tips: vec![resolve(&top, revision)?],
            published: vec!["--remotes=origin".into()],
            names: Vec::new(),
        },
        None => pushed_refs(&top)?,
    };
    let mut findings: Vec<Finding> = range
        .names
        .iter()
        .flat_map(|name| denylist.findings("a pushed ref name", name.as_bytes()))
        .collect();
    let mut selection = range.tips.join("\n");
    selection.push_str("\n--not\n");
    selection.push_str(&range.published.join("\n"));
    selection.push('\n');
    let commits = if range.tips.is_empty() {
        String::new()
    } else {
        git(&top, &["rev-list", "--stdin"], &selection)?
    };
    let blobs = outgoing_blobs(&top, &commits)?;
    let tags = tag_chain(&top, &range.tips)?;
    let mut wanted: Vec<String> = blobs.keys().cloned().collect();
    wanted.extend(commits.lines().map(str::to_owned));
    wanted.extend(tags.iter().cloned());
    let mut identity_count = 0;
    objects(&top, wanted, |id, kind, body| {
        let Some(body) = body else {
            findings.push(finding(
                id,
                0,
                "too-large",
                "an object over 64 MiB",
                "remove it",
            ));
            return;
        };
        if kind == "blob" {
            let paths = blobs.get(id).into_iter().flatten();
            findings.extend(scan_blob(&generic, &denylist, id, paths, &body));
        } else if kind == "commit" || kind == "tag" {
            identity_count += 1;
            findings.extend(scan_message(&generic, &denylist, id, kind, &body));
        }
    })?;
    say(&format!(
        "privacy-scan: outgoing: {} blobs, {identity_count} commits and tags",
        blobs.len()
    ))?;
    done(findings)
}

fn resolve(top: &Path, revision: &str) -> Result<String, Failure> {
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        revision,
    ];
    tools::text(top, "git", &args)
        .map(|id| id.trim().to_owned())
        .map_err(|_| Failure::Tool(format!("{} is no commit or tag", revision.escape_debug())))
}

fn exists(top: &Path, id: &str) -> Result<bool, Failure> {
    let output = tools::run(top, "git", &["--no-replace-objects", "cat-file", "-e", id])?;
    Ok(output.code == Some(0))
}

fn pushed_refs(top: &Path) -> Result<Outgoing, Failure> {
    let mut input = String::new();
    let read = std::io::stdin()
        .lock()
        .take(LARGEST_INPUT)
        .read_to_string(&mut input)
        .map_err(|error| Failure::Tool(format!("cannot read the pushed refs: {error}")))?;
    if input.trim().is_empty() || u64::try_from(read).is_ok_and(|read| read >= LARGEST_INPUT) {
        return Err(Failure::Tool(
            "nothing to scan: stdin has no pushed refs, or too many".into(),
        ));
    }
    let mut range = Outgoing {
        tips: Vec::new(),
        published: Vec::new(),
        names: Vec::new(),
    };
    for line in input.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let [local_name, local, remote_name, remote] = fields.as_slice() else {
            return Err(Failure::Tool("a line on stdin is not a pushed ref".into()));
        };
        let is_id = |id: &str| id.len() >= 40 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !is_id(local) || !is_id(remote) {
            return Err(Failure::Tool("a line on stdin is not a pushed ref".into()));
        }
        let zero = |id: &str| id.bytes().all(|byte| byte == b'0');
        if !zero(remote) && exists(top, remote)? {
            range.published.push((*remote).to_owned());
        }
        if !zero(local) {
            range.tips.push((*local).to_owned());
            range.names.push((*local_name).to_owned());
            range.names.push((*remote_name).to_owned());
        }
    }
    Ok(range)
}

fn outgoing_blobs(
    top: &Path,
    commits: &str,
) -> Result<BTreeMap<String, BTreeSet<String>>, Failure> {
    let mut blobs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let changes = git(
        top,
        &[
            "diff-tree",
            "--stdin",
            "-r",
            "-m",
            "--root",
            "--no-renames",
            "--no-commit-id",
            "-z",
        ],
        commits,
    )?;
    let mut fields = changes.split_terminator('\0');
    while let (Some(change), Some(path)) = (fields.next(), fields.next()) {
        let parts: Vec<&str> = change.split(' ').collect();
        let [_, mode, _, id, _] = parts.as_slice() else {
            return Err(Failure::Tool(
                "git diff-tree printed something unexpected".into(),
            ));
        };
        match *mode {
            "000000" => {}
            "160000" => {
                return Err(Failure::Tool("an outgoing commit has a submodule".into()));
            }
            _ => {
                blobs
                    .entry((*id).to_owned())
                    .or_default()
                    .insert(path.to_owned());
            }
        }
    }
    Ok(blobs)
}

fn tag_chain(top: &Path, tips: &[String]) -> Result<Vec<String>, Failure> {
    let mut tags = Vec::new();
    for tip in tips {
        let mut id = tip.clone();
        loop {
            let kind = tools::text(top, "git", &["--no-replace-objects", "cat-file", "-t", &id])?;
            match kind.trim() {
                "tag" => {}
                "commit" => break,
                other => {
                    return Err(Failure::Tool(format!(
                        "{tip} names a {other}, not a commit"
                    )));
                }
            }
            let body = tools::run(
                top,
                "git",
                &["--no-replace-objects", "cat-file", "tag", &id],
            )?;
            let text = String::from_utf8_lossy(&body.stdout).into_owned();
            let target = text
                .lines()
                .next()
                .and_then(|line| line.strip_prefix("object "));
            let target = target.ok_or_else(|| Failure::Tool(format!("{id} is a broken tag")))?;
            let next = target.to_owned();
            tags.push(std::mem::replace(&mut id, next));
        }
    }
    Ok(tags)
}

fn scan_blob<'a>(
    generic: &Generic,
    denylist: &Denylist,
    id: &str,
    paths: impl Iterator<Item = &'a String>,
    body: &[u8],
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for path in paths {
        let named = denylist.findings(id, path.as_bytes());
        let label = if named.is_empty() { path } else { id };
        findings.extend(named);
        findings.extend(denylist.findings(label, body));
        findings.extend(generic.scan(path, body).into_iter().map(|mut found| {
            label.clone_into(&mut found.file);
            found
        }));
    }
    findings
}

fn scan_message(
    generic: &Generic,
    denylist: &Denylist,
    id: &str,
    kind: &str,
    body: &[u8],
) -> Vec<Finding> {
    let shown = without_signature(body, kind == "tag");
    let label = format!("{kind} {id}");
    let mut findings = denylist.findings(&label, &shown);
    let split = shown.windows(2).position(|pair| pair == b"\n\n");
    let (head, message) = shown.split_at(split.unwrap_or(shown.len()));
    for (rule, span) in generic.spans("", message) {
        let (why, fix) = explain(rule);
        let line = line_of(message, span.start);
        findings.push(finding(&label, line, rule, why, fix));
    }
    let wanted: &[&[u8]] = if kind == "tag" {
        &[b"tagger "]
    } else {
        &[b"author ", b"committer "]
    };
    for key in wanted {
        let known = head
            .split(|byte| *byte == b'\n')
            .find_map(|line| line.strip_prefix(*key))
            .and_then(|person| {
                let end = person.iter().rposition(|byte| *byte == b'>')?;
                std::str::from_utf8(person.get(..=end)?).ok()
            })
            .is_some_and(|person| generic.identities.contains(person));
        if !known {
            let role = String::from_utf8_lossy(key);
            let why = format!("the {role}is not the project's identity");
            let fix =
                "set user.name and user.email to the line in checks/identity.txt and commit again";
            findings.push(finding(&label, 0, "foreign-identity", why, fix));
        }
    }
    findings
}

fn without_signature(body: &[u8], tag: bool) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut in_header = true;
    let mut in_signature = false;
    let mut in_armour = false;
    for line in body.split_inclusive(|byte| *byte == b'\n') {
        if in_header && line == b"\n" {
            in_header = false;
            in_signature = false;
        }
        if in_header {
            let continues = line.starts_with(b" ");
            in_signature = line.starts_with(b"gpgsig") || (in_signature && continues);
        } else if tag
            && line.starts_with(b"-----BEGIN ")
            && line.trim_ascii_end().ends_with(b"SIGNATURE-----")
        {
            in_armour = true;
        }
        if !in_signature && !in_armour {
            kept.extend_from_slice(line);
        }
        if line.starts_with(b"-----END ") {
            in_armour = false;
        }
    }
    kept
}

fn git(top: &Path, args: &[&str], input: &str) -> Result<String, Failure> {
    let shown = args.first().copied().unwrap_or_default();
    let failed = |why: &str| Failure::Tool(format!("git {shown}: {why}"));
    let mut child = Command::new("git")
        .current_dir(top)
        .arg("--no-replace-objects")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| failed(&error.to_string()))?;
    let mut stdin = child.stdin.take().ok_or_else(|| failed("no stdin"))?;
    let input = input.to_owned();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child
        .wait_with_output()
        .map_err(|error| failed(&error.to_string()))?;
    let written = writer.join().is_ok_and(|result| result.is_ok());
    if !output.status.success() || !written {
        return Err(failed("it failed"));
    }
    String::from_utf8(output.stdout).map_err(|_| failed("a path is not UTF-8"))
}

fn objects(
    top: &Path,
    ids: Vec<String>,
    mut each: impl FnMut(&str, &str, Option<Vec<u8>>),
) -> Outcome {
    let failed = |why: String| Failure::Tool(format!("git cat-file: {why}"));
    let mut child = Command::new("git")
        .current_dir(top)
        .args(["--no-replace-objects", "cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| failed(error.to_string()))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(failed("no pipes".into()));
    };
    let count = ids.len();
    let writer = std::thread::spawn(move || ids.iter().try_for_each(|id| writeln!(stdin, "{id}")));
    let mut reader = BufReader::new(stdout);
    for _ in 0..count {
        let mut header = String::new();
        reader
            .by_ref()
            .take(256)
            .read_line(&mut header)
            .map_err(|error| failed(error.to_string()))?;
        let fields: Vec<&str> = header.split_whitespace().collect();
        let [id, kind, size] = fields.as_slice() else {
            return Err(failed("an object is missing".into()));
        };
        let size: u64 = size
            .parse()
            .map_err(|_| failed("an object has no size".into()))?;
        let mut content = reader.by_ref().take(size);
        let body = if size > tools::LARGEST {
            std::io::copy(&mut content, &mut std::io::sink())
                .map_err(|error| failed(error.to_string()))?;
            None
        } else {
            let mut body = Vec::new();
            content
                .read_to_end(&mut body)
                .map_err(|error| failed(error.to_string()))?;
            if u64::try_from(body.len()).is_ok_and(|length| length != size) {
                return Err(failed("an object is cut short".into()));
            }
            Some(body)
        };
        reader
            .read_exact(&mut [0])
            .map_err(|error| failed(error.to_string()))?;
        each(id, kind, body);
    }
    let written = writer.join().is_ok_and(|result| result.is_ok());
    let ended = child.wait().is_ok_and(|status| status.success());
    if written && ended {
        Ok(())
    } else {
        Err(failed("it failed".into()))
    }
}
