use serde_json::Value;
use std::collections::BTreeSet;
use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub type Checked<T = ()> = Result<T, Box<dyn Error>>;

const PERSON: &str = "Tester <tester@example.org>";

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

pub fn slot() -> Checked<File> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(folder)?;
    let locks = [
        File::create(folder.join("slot-0.lock"))?,
        File::create(folder.join("slot-1.lock"))?,
    ];
    loop {
        for lock in &locks {
            if lock.try_lock().is_ok() {
                return Ok(lock.try_clone()?);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub struct Shown {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Shown {
    pub fn findings(&self) -> Vec<Value> {
        self.stdout
            .lines()
            .chain(self.stderr.lines())
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|value| value.get("rule").is_some())
            .collect()
    }

    pub fn rules(&self) -> BTreeSet<String> {
        self.findings()
            .iter()
            .filter_map(|found| found.get("rule")?.as_str().map(str::to_owned))
            .collect()
    }

    pub fn has(&self, file: &str, rule: &str) -> bool {
        self.findings().iter().any(|found| {
            let field = |key: &str| found.get(key).and_then(Value::as_str);
            field("file") == Some(file) && field("rule") == Some(rule)
        })
    }

    #[track_caller]
    pub fn passes(&self) {
        assert_eq!(self.code, Some(0), "{}\n{}", self.stdout, self.stderr);
    }

    #[track_caller]
    pub fn fails_with(&self, rules: &[&str]) {
        assert_eq!(self.code, Some(2), "{}\n{}", self.stdout, self.stderr);
        let expected: BTreeSet<String> = rules.iter().map(|rule| (*rule).to_owned()).collect();
        assert_eq!(self.rules(), expected, "{}\n{}", self.stdout, self.stderr);
    }

    #[track_caller]
    pub fn says(&self, text: &str) {
        assert_eq!(self.code, Some(2), "{}\n{}", self.stdout, self.stderr);
        assert!(
            self.stderr.contains(text),
            "{text} is not in {}",
            self.stderr
        );
    }
}

pub struct Fixture {
    pub root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

impl Fixture {
    pub fn new(name: &str) -> Checked<Self> {
        let place = format!("{name}-{}", std::process::id());
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(place);
        if root.exists() {
            std::fs::remove_dir_all(&root)?;
        }
        std::fs::create_dir_all(&root)?;
        let fixture = Self { root };
        fixture.git(&["init", "--quiet", "-b", "main"])?;
        fixture.write(".gitignore", "/target/\n/ignored/\n")?;
        fixture.write("checks/identity.txt", PERSON)?;
        fixture.write("NOTICE", "Project\nLicence\n")?;
        let allowlist = std::fs::read_to_string(repository().join("checks/publish-allowlist.txt"))?;
        fixture.write("checks/publish-allowlist.txt", &allowlist)?;
        fixture.commit("Start")?;
        Ok(fixture)
    }

    pub fn write(&self, path: &str, text: &str) -> Checked {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
        Ok(std::fs::write(path, text)?)
    }

    pub fn append(&self, path: &str, text: &str) -> Checked {
        let before = std::fs::read_to_string(self.root.join(path))?;
        self.write(path, &(before + text))
    }

    pub fn delete(&self, path: &str) -> Checked {
        Ok(std::fs::remove_file(self.root.join(path))?)
    }

    pub fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        for (name, _) in std::env::vars_os() {
            let shown = name.to_string_lossy();
            let ours = ["NEXTEST", "CARGO_PKG_", "CARGO_MANIFEST_", "CARGO_BIN_"]
                .iter()
                .any(|prefix| shown.starts_with(prefix));
            if ours || shown == "CLIPPY_CONF_DIR" {
                command.env_remove(&name);
            }
        }
        command
            .current_dir(&self.root)
            .env("CARGO_TARGET_DIR", self.root.join("target"))
            .env("CARGO_BUILD_JOBS", "2")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null");
        for role in ["AUTHOR", "COMMITTER"] {
            command
                .env(format!("GIT_{role}_NAME"), "Tester")
                .env(format!("GIT_{role}_EMAIL"), "tester@example.org");
        }
        command
    }

    pub fn git(&self, args: &[&str]) -> Checked<String> {
        let output = self.command("git").args(args).output()?;
        if !output.status.success() {
            let why = String::from_utf8_lossy(&output.stderr).into_owned();
            return Err(format!("git {args:?}: {why}").into());
        }
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }

    pub fn commit(&self, message: &str) -> Checked<String> {
        self.git(&["add", "-A"])?;
        self.git(&["commit", "--quiet", "--allow-empty", "-m", message])?;
        self.git(&["rev-parse", "HEAD"])
    }

    pub fn lock(&self, manifest: &str) -> Checked {
        let args = [
            "generate-lockfile",
            "--offline",
            "--manifest-path",
            manifest,
        ];
        let output = self.command("cargo").args(args).output()?;
        if output.status.success() {
            return Ok(());
        }
        Err(String::from_utf8_lossy(&output.stderr).into_owned().into())
    }

    pub fn xtask(&self, args: &[&str]) -> Checked<Shown> {
        self.xtask_with(args, "", &[])
    }

    pub fn xtask_with(&self, args: &[&str], stdin: &str, env: &[(&str, &Path)]) -> Checked<Shown> {
        let mut command = self.command(env!("CARGO_BIN_EXE_xtask"));
        command.args(args).envs(env.iter().copied());
        shown(command, stdin)
    }
}

pub fn shown(mut command: Command, stdin: &str) -> Checked<Shown> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(stdin.as_bytes()).ok();
    }
    let output = child.wait_with_output()?;
    Ok(Shown {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

pub fn package(name: &str, licence: &str, rest: &str) -> String {
    format!(
        "[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2024\"\nlicense = \"{licence}\"\n\n{rest}\n"
    )
}
