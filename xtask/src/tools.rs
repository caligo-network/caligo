use crate::report::{Failure, Outcome, finding};
use std::collections::BTreeSet;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const NIGHTLY: &str = "+nightly-2026-12-15";
pub const LARGEST: u64 = 64 * 1024 * 1024;

const LONGEST_PAUSE: Duration = Duration::from_millis(100);

static GUARD: OnceLock<Guard> = OnceLock::new();

pub struct Output {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    pub fn tail(&self) -> String {
        let text = String::from_utf8_lossy(&self.stderr);
        let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
        let from = lines.len().saturating_sub(12);
        lines.get(from..).unwrap_or_default().join("\n")
    }
}

pub struct Guard {
    pub limit_kib: u64,
    pub deadline: Instant,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Stopped {
    Memory { peak_kib: u64 },
    Time,
}

impl Guard {
    pub fn install(self) -> Outcome {
        GUARD
            .set(self)
            .map_err(|_| Failure::Tool("the limits were set twice".into()))
    }

    pub fn run(&self, mut command: Command) -> Result<Result<Output, Stopped>, Failure> {
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|error| cannot_start(&command, &error))?;
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        let mut pause = Duration::from_millis(2);
        let status = loop {
            let ended = child
                .try_wait()
                .map_err(|error| Failure::Tool(format!("cannot wait for a child: {error}")))?;
            if let Some(status) = ended {
                break status;
            }
            let used = below(std::process::id());
            let stopped = if used > self.limit_kib {
                Stopped::Memory { peak_kib: used }
            } else if Instant::now() >= self.deadline {
                Stopped::Time
            } else {
                std::thread::sleep(pause);
                pause = (pause * 2).min(LONGEST_PAUSE);
                continue;
            };
            kill_group(child.id())?;
            child
                .wait()
                .map_err(|error| Failure::Tool(format!("cannot wait for a child: {error}")))?;
            return Ok(Err(stopped));
        };
        Ok(Ok(Output {
            code: status.code(),
            stdout: joined(stdout)?,
            stderr: joined(stderr)?,
        }))
    }
}

fn cannot_start(command: &Command, error: &std::io::Error) -> Failure {
    let program = command.get_program().to_string_lossy();
    Failure::Tool(format!("cannot start {program}: {error}"))
}

fn kill_group(id: u32) -> Outcome {
    let status = Command::new("/usr/bin/kill")
        .args(["-KILL", "--", &format!("-{id}")])
        .status();
    match status {
        Ok(status) if status.success() => Ok(()),
        _ => Err(Failure::Tool(format!("cannot kill process group {id}"))),
    }
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> JoinHandle<Option<Vec<u8>>> {
    std::thread::spawn(move || {
        let mut pipe = pipe?;
        let mut bytes = Vec::new();
        pipe.by_ref().take(LARGEST).read_to_end(&mut bytes).ok()?;
        let more = std::io::copy(&mut pipe, &mut std::io::sink()).ok()?;
        (more == 0).then_some(bytes)
    })
}

fn joined(reader: JoinHandle<Option<Vec<u8>>>) -> Result<Vec<u8>, Failure> {
    reader
        .join()
        .ok()
        .flatten()
        .ok_or_else(|| Failure::Tool("the output of a child is unreadable or over 64 MiB".into()))
}

fn below(root: u32) -> u64 {
    let mut processes: Vec<(u32, u32, u64)> = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return u64::MAX;
    };
    for entry in entries.flatten() {
        let Some(id) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse().ok())
        else {
            continue;
        };
        let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let field = |key: &str| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|value| value.parse::<u64>().ok())
        };
        let parent = field("PPid:").and_then(|value| u32::try_from(value).ok());
        processes.push((id, parent.unwrap_or(0), field("VmRSS:").unwrap_or(0)));
    }
    let mut family = BTreeSet::from([root]);
    let mut sum = 0u64;
    loop {
        let before = family.len();
        for (id, parent, kib) in &processes {
            if family.contains(parent) && family.insert(*id) {
                sum = sum.saturating_add(*kib);
            }
        }
        if family.len() == before {
            return sum;
        }
    }
}

pub fn command(dir: &Path, program: &str, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.current_dir(dir).args(args);
    command
}

pub fn run_command(command: Command) -> Result<Output, Failure> {
    let unlimited = Guard {
        limit_kib: u64::MAX,
        deadline: Instant::now() + Duration::from_secs(86_400),
    };
    match GUARD.get().unwrap_or(&unlimited).run(command)? {
        Ok(output) => Ok(output),
        Err(Stopped::Memory { peak_kib }) => Err(Failure::Findings(vec![finding(
            "",
            0,
            "rss-limit",
            format!("the check used {} MiB and was stopped", peak_kib / 1024),
            "find what makes the compiler use so much memory, or raise --max-rss-gib",
        )])),
        Err(Stopped::Time) => Err(Failure::Findings(vec![finding(
            "",
            0,
            "check-timeout",
            "the check ran out of time and was stopped",
            "run scripts/xc xtask check-edit by hand on the file to warm the cache, then edit again",
        )])),
    }
}

pub fn run(dir: &Path, program: &str, args: &[&str]) -> Result<Output, Failure> {
    run_command(command(dir, program, args))
}

pub fn text(dir: &Path, program: &str, args: &[&str]) -> Result<String, Failure> {
    let output = run(dir, program, args)?;
    if output.code != Some(0) {
        let shown = args.join(" ");
        return Err(Failure::Tool(format!(
            "{program} {shown} failed: {}",
            output.tail()
        )));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| Failure::Tool(format!("{program} printed text that is not UTF-8")))
}

pub fn stream(dir: &Path, program: &str, args: &[&str]) -> Outcome {
    let mut command = command(dir, program, args);
    let status = command
        .status()
        .map_err(|error| cannot_start(&command, &error))?;
    if status.success() {
        return Ok(());
    }
    let shown = args.join(" ");
    Err(Failure::Tool(format!(
        "{program} {shown} ended with {status}"
    )))
}

pub fn top() -> Result<PathBuf, Failure> {
    let shown = text(Path::new("."), "git", &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(shown.trim_end_matches('\n')))
}

pub fn names(raw: &str) -> Vec<String> {
    raw.split_terminator('\0').map(str::to_owned).collect()
}

pub fn listed(top: &Path, paths: &[String]) -> Result<Vec<String>, Failure> {
    let mut args = vec![
        "--literal-pathspecs",
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
    ];
    args.extend(paths.iter().map(String::as_str));
    let mut files = names(&text(top, "git", &args)?);
    files.sort();
    files.dedup();
    files.retain(|file| {
        std::fs::symlink_metadata(top.join(file)).is_ok_and(|metadata| metadata.is_file())
    });
    Ok(files)
}

pub fn everything(top: &Path) -> Result<Vec<String>, Failure> {
    let files = listed(top, &[".".to_owned()])?;
    if files.is_empty() {
        return Err(Failure::Tool("git lists no files in this checkout".into()));
    }
    Ok(files)
}

pub fn too_large(top: &Path, file: &str) -> bool {
    std::fs::metadata(top.join(file)).is_ok_and(|metadata| metadata.len() > LARGEST)
}

pub fn read(top: &Path, file: &str) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::new();
    std::fs::File::open(top.join(file))
        .and_then(|open| open.take(LARGEST).read_to_end(&mut bytes))
        .map_err(|error| Failure::Tool(format!("cannot read {}: {error}", file.escape_debug())))?;
    Ok(bytes)
}

pub fn read_text(top: &Path, file: &str) -> Result<String, Failure> {
    String::from_utf8(read(top, file)?)
        .map_err(|_| Failure::Tool(format!("{} is not UTF-8", file.escape_debug())))
}

pub fn read_toml(top: &Path, file: &str) -> Result<toml::Table, Failure> {
    read_text(top, file)?
        .parse()
        .map_err(|error| Failure::Tool(format!("{file} is not valid TOML: {error}")))
}

pub fn write(path: &Path, bytes: &[u8]) -> Outcome {
    let parent = path.parent().unwrap_or(path);
    std::fs::create_dir_all(parent)
        .and_then(|()| std::fs::write(path, bytes))
        .map_err(|error| Failure::Tool(format!("cannot write {}: {error}", path.display())))
}

pub fn lines(top: &Path, file: &str) -> Result<Vec<String>, Failure> {
    let lines: Vec<String> = read_text(top, file)?
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        return Err(Failure::Tool(format!("{file} is empty")));
    }
    Ok(lines)
}

pub fn metadata(top: &Path, manifest: &str) -> Result<serde_json::Value, Failure> {
    let shown = text(
        top,
        "cargo",
        &[
            "metadata",
            "--offline",
            "--locked",
            "--format-version",
            "1",
            "--manifest-path",
            manifest,
        ],
    )?;
    serde_json::from_str(&shown)
        .map_err(|error| Failure::Tool(format!("cargo metadata printed bad JSON: {error}")))
}

pub fn today() -> Result<i64, Failure> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| i64::try_from(time.as_secs() / 86_400).ok())
        .ok_or_else(|| Failure::Tool("the clock is before 1970".into()))
}

pub fn day(iso: &str) -> Option<i64> {
    let parts: Vec<&str> = iso.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return None;
    };
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if (year.len(), month.len(), day.len()) != (4, 2, 2) || !parts.iter().all(|part| digits(part)) {
        return None;
    }
    let (year, month, day): (i64, i64, i64) =
        (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let longest = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if day < 1 || day > longest {
        return None;
    }
    let shifted = if month > 2 { year } else { year - 1 };
    let from_march = (month + 9) % 12;
    let days = 365 * shifted + shifted.div_euclid(4) - shifted.div_euclid(100)
        + shifted.div_euclid(400)
        + (153 * from_march + 2) / 5
        + day
        - 1;
    Some(days - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(day("1970-01-01"), Some(0));
        assert_eq!(day("1970-03-01"), Some(59));
        assert_eq!(day("2024-02-29"), Some(19_782));
        assert_eq!(day("2026-12-22"), Some(20_809));
        for bad in [
            "2026-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-1-1",
            "26-01-01",
            "2026-01-+1",
            "",
            "2026-01-01-01",
        ] {
            assert_eq!(day(bad), None, "{bad}");
        }
    }

    fn guarded(limit_kib: u64, wait: Duration, script: &str) -> Option<Result<Output, Stopped>> {
        let guard = Guard {
            limit_kib,
            deadline: Instant::now() + wait,
        };
        let command = command(Path::new("/"), "/usr/bin/sh", &["-c", script]);
        guard.run(command).ok()
    }

    #[test]
    fn a_child_past_the_deadline_is_killed_with_its_children() {
        let started = Instant::now();
        let result = guarded(u64::MAX, Duration::from_millis(300), "sleep 60 & wait");
        assert!(matches!(result, Some(Err(Stopped::Time))));
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn a_child_over_the_limit_is_stopped() {
        let result = guarded(1, Duration::from_secs(60), "sleep 60");
        assert!(matches!(result, Some(Err(Stopped::Memory { .. }))));
    }

    #[test]
    fn a_child_inside_the_limits_keeps_its_output() {
        let result = guarded(
            u64::MAX,
            Duration::from_secs(60),
            "echo out; echo err >&2; exit 3",
        );
        let shown = result
            .and_then(Result::ok)
            .map(|output| (output.code, output.stdout, output.stderr));
        assert_eq!(shown, Some((Some(3), b"out\n".to_vec(), b"err\n".to_vec())));
    }
}
