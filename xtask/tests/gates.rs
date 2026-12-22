#[cfg(test)]
mod common;

use common::{Checked, Fixture, package, repository, slot};
use std::fmt::Write;
use std::path::Path;

const FREE: &str = "MIT OR Apache-2.0";
const CRATES_IO_CRATE: &str = "subtle = \"=2.6.1\"";
const GRAPH: &str = "| a | subtle | none |\n| b | none | none |\n";

fn private_address() -> String {
    ["192", "168", "1", "7"].join(".")
}

fn replace(fixture: &Fixture, path: &str, from: &str, to: &str) -> Checked {
    let before = std::fs::read_to_string(fixture.root.join(path))?;
    assert!(before.contains(from), "{path} has no {from}");
    fixture.write(path, &before.replace(from, to))
}

fn sdk(name: &str) -> Checked<Fixture> {
    let fixture = Fixture::new(name)?;
    let manifest = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"third/*\"]\n";
    fixture.write("Cargo.toml", manifest)?;
    let needs = "[dependencies]\nhelper = { path = \"../../third/helper\" }";
    fixture.write(
        "crates/caligo-ffi/Cargo.toml",
        &package("caligo-ffi", FREE, needs),
    )?;
    fixture.write("crates/caligo-ffi/src/lib.rs", "")?;
    third(&fixture, "helper", "MIT", "")?;
    for file in ["about.toml", "about.hbs"] {
        fixture.write(file, &std::fs::read_to_string(repository().join(file))?)?;
    }
    fixture.lock("Cargo.toml")?;
    Ok(fixture)
}

fn third(fixture: &Fixture, name: &str, licence: &str, rest: &str) -> Checked {
    let text = std::fs::read_to_string(repository().join("LICENSE-MIT"))?;
    fixture.write(
        &format!("third/{name}/Cargo.toml"),
        &package(name, licence, rest),
    )?;
    fixture.write(&format!("third/{name}/src/lib.rs"), "")?;
    fixture.write(&format!("third/{name}/LICENSE"), &text)
}

#[test]
fn selftest_sdk_audit() -> Checked {
    let _slot = slot()?;
    let fixture = sdk("sdk-audit")?;
    fixture.xtask(&["notices"])?.passes();
    fixture.xtask(&["sdk-audit"])?.passes();

    third(&fixture, "cc", "MIT", "")?;
    third(
        &fixture,
        "helper",
        "MIT",
        "[build-dependencies]\ncc = { path = \"../cc\" }",
    )?;
    fixture.write("third/helper/build.rs", "fn main() {}")?;
    fixture.lock("Cargo.toml")?;
    fixture.xtask(&["sdk-audit"])?.fails_with(&["c-toolchain"]);
    fixture.delete("third/helper/build.rs")?;

    for licence in ["GPL-3.0-or-later", "MIT OR LGPL-2.1-only", "MPL-2.0"] {
        third(&fixture, "helper", licence, "")?;
        fixture.lock("Cargo.toml")?;
        fixture.xtask(&["sdk-audit"])?.fails_with(&["licence"]);
    }

    third(&fixture, "helper", "MIT", "")?;
    replace(
        &fixture,
        "third/helper/Cargo.toml",
        "license",
        "links = \"z\"\nlicense",
    )?;
    fixture.write("third/helper/build.rs", "fn main() {}")?;
    fixture.lock("Cargo.toml")?;
    fixture.xtask(&["sdk-audit"])?.fails_with(&["native-link"]);
    fixture.delete("third/helper/build.rs")?;

    let gpl = "[dependencies]\ncaligo-relay = { path = \"../../crates/caligo-relay\" }";
    third(&fixture, "helper", "MIT", gpl)?;
    fixture.write(
        "crates/caligo-relay/Cargo.toml",
        &package("caligo-relay", "GPL-3.0-or-later", ""),
    )?;
    fixture.write("crates/caligo-relay/src/lib.rs", "")?;
    fixture.lock("Cargo.toml")?;
    fixture
        .xtask(&["sdk-audit"])?
        .fails_with(&["gpl-side-crate"]);
    Ok(())
}

#[test]
fn selftest_sdk_audit_counts_and_compares_notices() -> Checked {
    let _slot = slot()?;
    let fixture = sdk("sdk-audit-count")?;
    fixture.xtask(&["notices"])?.passes();
    let mut needs = "[dependencies]\n".to_owned();
    for number in 1..=74 {
        third(&fixture, &format!("part{number}"), "MIT", "")?;
        writeln!(needs, "part{number} = {{ path = \"../part{number}\" }}")?;
    }
    third(&fixture, "helper", "MIT", &needs)?;
    fixture.lock("Cargo.toml")?;
    fixture
        .xtask(&["sdk-audit"])?
        .fails_with(&["stale-notices"]);
    third(&fixture, "part75", "MIT", "")?;
    writeln!(needs, "part75 = {{ path = \"../part75\" }}")?;
    third(&fixture, "helper", "MIT", &needs)?;
    fixture.lock("Cargo.toml")?;
    fixture
        .xtask(&["sdk-audit"])?
        .fails_with(&["too-many-crates"]);
    Ok(())
}

#[test]
fn selftest_notices() -> Checked {
    let _slot = slot()?;
    let fixture = sdk("notices")?;
    let output = "bindings/unity/network.caligo.sdk/THIRD-PARTY-NOTICES.txt";
    fixture.xtask(&["notices"])?.passes();
    fixture.xtask(&["notices", "--check"])?.passes();
    fixture.append(output, "x")?;
    fixture
        .xtask(&["notices", "--check"])?
        .fails_with(&["stale-notices"]);
    fixture.xtask(&["notices"])?.passes();

    let revision = "0123456789abcdef0123456789abcdef01234567";
    let block = format!(
        "\nFile: third/helper/src/lib.rs\nOrigin: https://example.org/a\nSource: src/a.rs\n\
         Revision: {revision}\nLicence: MIT\nCopyright: 2026 A\nChanges: none\n"
    );
    fixture.append("NOTICE", &block)?;
    fixture.xtask(&["notices", "--check"])?.passes();
    for (from, to) in [
        (revision, "main"),
        ("lib.rs", "gone.rs"),
        ("Changes: none\n", ""),
        ("Licence: MIT", "License: MIT"),
        ("https://", "git://"),
        ("Copyright: 2026 A", "Copyright:"),
    ] {
        let whole = std::fs::read_to_string(fixture.root.join("NOTICE"))?;
        replace(&fixture, "NOTICE", from, to)?;
        fixture
            .xtask(&["notices", "--check"])?
            .fails_with(&["notice-block"]);
        fixture.write("NOTICE", &whole)?;
    }

    fixture.delete("third/helper/LICENSE")?;
    fixture
        .xtask(&["notices"])?
        .says("no real licence text for helper 1.0.0");
    Ok(())
}

#[test]
fn selftest_comment_scan() -> Checked {
    let fixture = Fixture::new("comment-scan")?;
    let cases = [
        ("a.rs", "fn a() { let b = \"// no\"; }\n", "// x\n"),
        ("a.cs", "class A { string b = @\"// no\"; }\n", "/* x */\n"),
        ("a.c", "char *a = \"/* no */\";\n", "// x\n"),
        ("a.cpp", "auto a = R\"(// no)\";\n", "/* x */\n"),
        ("a.toml", "a = \"# no\"\n", "# x\n"),
        ("a.yml", "a: '# no'\n", "b: c # x\n"),
        ("a.spthy", "theory A begin end\n", "// x\n"),
        ("a.pv", "process 0\n", "(* x *)\n"),
        ("a.service", "[Unit]\n", "# x\n"),
        (
            "run",
            "#!/usr/bin/bash\n(($#)) || echo ${#a[@]} a#b\n",
            "echo # x\n",
        ),
    ];
    for (file, clean, _) in cases {
        fixture.write(file, clean)?;
    }
    fixture.write("vectors/external/a.rs", "// theirs\n")?;
    fixture.write("Cargo.lock", "# cargo\n")?;
    fixture.xtask(&["comment-scan", "."])?.passes();
    for (file, clean, comment) in cases {
        fixture.append(file, comment)?;
        let result = fixture.xtask(&["comment-scan", "."])?;
        result.fails_with(&["comment"]);
        assert!(result.has(file, "comment"));
        fixture.write(file, clean)?;
    }

    fixture.write("a.rs", "#![doc = \"text\"]\n")?;
    fixture
        .xtask(&["comment-scan", "a.rs"])?
        .fails_with(&["comment"]);
    fixture.write("a.rs", "#![doc = include_str!(\"a.md\")]\n")?;
    fixture.xtask(&["comment-scan", "a.rs"])?.passes();
    fixture.write("a.rs", "let a = \"open\n")?;
    fixture
        .xtask(&["comment-scan", "a.rs"])?
        .fails_with(&["unreadable"]);
    fixture
        .xtask(&["comment-scan", "gone"])?
        .says("no file to read");
    fixture.xtask(&["comment-scan"])?.says("usage");

    let licensed = "// Copyright 2020 A\n// MIT licence\nfn a() {}\n";
    fixture.write("a.rs", licensed)?;
    fixture
        .xtask(&["comment-scan", "a.rs"])?
        .fails_with(&["comment"]);
    fixture.append("NOTICE", "\nFile: a.rs\n")?;
    fixture.xtask(&["comment-scan", "a.rs"])?.passes();
    fixture.append("a.rs", "// more\n")?;
    fixture
        .xtask(&["comment-scan", "a.rs"])?
        .fails_with(&["comment"]);
    fixture.write("a.rs", "// just words\nfn a() {}\n")?;
    fixture
        .xtask(&["comment-scan", "a.rs"])?
        .fails_with(&["comment"]);
    Ok(())
}

fn ledger(blocks: &str, tests: &str) -> String {
    format!(
        "## Unsafe blocks\n\n| File | Function | Invariant | Miri test |\n|---|---|---|---|\n{blocks}\n\
         ## Tests Miri does not run\n\n| File | Test | Reason |\n|---|---|---|\n{tests}\n"
    )
}

#[test]
fn selftest_unsafe_ledger() -> Checked {
    let fixture = Fixture::new("unsafe-ledger")?;
    let source = "pub fn read() { unsafe { b() } }\n#[test]\nfn reads() {}\n";
    let file = "crates/caligo-ffi/src/lib.rs";
    let row = format!("| {file} | read | b has no contract | reads |\n");
    let in_module = row.replace("| reads |", "| tests::reads |");
    fixture.write(file, source)?;
    fixture.write("docs/unsafe-ledger.md", &ledger(&row, ""))?;
    fixture.xtask(&["unsafe-ledger"])?.passes();

    fixture.write("docs/unsafe-ledger.md", &ledger("", ""))?;
    fixture
        .xtask(&["unsafe-ledger"])?
        .fails_with(&["unsafe-not-in-ledger"]);
    fixture.write("docs/unsafe-ledger.md", &ledger(&row.repeat(2), ""))?;
    fixture
        .xtask(&["unsafe-ledger"])?
        .fails_with(&["ledger-row-without-block"]);

    fixture.write("docs/unsafe-ledger.md", &ledger(&row, ""))?;
    fixture.write(file, &source.replace("fn read(", "fn moved("))?;
    let moved = ["unsafe-not-in-ledger", "ledger-row-without-block"];
    fixture.xtask(&["unsafe-ledger"])?.fails_with(&moved);

    let skipped = source.replace("#[test]", "#[test]\n#[cfg_attr(miri, ignore)]");
    fixture.write(file, &skipped)?;
    let both = ["miri-test-missing", "miri-skip-not-listed"];
    fixture.xtask(&["unsafe-ledger"])?.fails_with(&both);
    let reason = format!("| {file} | reads | needs a socket |\n");
    fixture.write("docs/unsafe-ledger.md", &ledger(&row, &reason))?;
    fixture
        .xtask(&["unsafe-ledger"])?
        .fails_with(&["miri-test-missing"]);

    fixture.write("docs/unsafe-ledger.md", &ledger(&in_module, ""))?;
    let inside = "pub fn read() { unsafe { b() } }\n#[cfg(CONDITION)]\nmod tests {\n    \
                  #[test]\n    fn reads() { super::read(); }\n}\n";
    fixture.write(file, &inside.replace("CONDITION", "test"))?;
    fixture.xtask(&["unsafe-ledger"])?.passes();
    fixture.write(file, &inside.replace("CONDITION", "all(test, not(miri))"))?;
    let hidden = ["miri-cfg", "miri-test-missing"];
    fixture.xtask(&["unsafe-ledger"])?.fails_with(&hidden);
    fixture.write(file, &inside.replace("CONDITION", "all(test, loom)"))?;
    fixture
        .xtask(&["unsafe-ledger"])?
        .fails_with(&["miri-test-missing"]);
    for switch in [
        "cfg_attr(debug_assertions, ignore = \"slow\")",
        "cfg_attr(debug_assertions, cfg(windows))",
        "cfg_attr(not(feature = \"slow\"), ignore)",
    ] {
        let clean = inside.replace("CONDITION", "test");
        let on_test = clean.replace("#[test]", &format!("#[test]\n#[{switch}]"));
        let on_module = inside.replace("cfg(CONDITION)", switch);
        let on_file = format!("#![{switch}]\n{clean}");
        for planted in [on_test, on_module, on_file] {
            fixture.write(file, &planted)?;
            fixture
                .xtask(&["unsafe-ledger"])?
                .fails_with(&["miri-test-missing"]);
        }
    }
    fixture.write(file, "pub fn read() { unsafe { b() } }\n")?;
    fixture.write("docs/unsafe-ledger.md", &ledger(&row, ""))?;
    let apart = "crates/caligo-ffi/tests/reads.rs";
    fixture.write(apart, "#![cfg(not(miri))]\n#[test]\nfn reads() {}\n")?;
    fixture.xtask(&["unsafe-ledger"])?.fails_with(&hidden);
    fixture.delete(apart)?;

    fixture.write(file, source)?;
    fixture.write("crates/caligo-wire/src/lib.rs", "fn a() { unsafe {} }\n")?;
    fixture
        .xtask(&["unsafe-ledger"])?
        .fails_with(&["unsafe-outside-ffi"]);
    Ok(())
}

#[test]
fn selftest_unsafe_ledger_full_paths() -> Checked {
    let fixture = Fixture::new("unsafe-ledger-paths")?;
    let file = "crates/caligo-ffi/src/lib.rs";
    let in_module = format!("| {file} | read | b has no contract | tests::reads |\n");
    let missing: &[&str] = &["miri-test-missing"];
    let with_path: &[&str] = &["hidden-source", "miri-test-missing"];
    let block = "pub fn read() { unsafe { b() } }\n";
    let other = "mod other { #[test] fn reads() {} }\n";
    let skipped = "mod tests { #[test] #[cfg_attr(miri, ignore = \"slow\")] fn reads() {} }\n";
    for (line, reason, rules) in [
        (
            "#[cfg(windows)]\n#[path = \"checks_win.rs\"]\nmod tests;\n",
            "",
            with_path,
        ),
        (
            skipped,
            "| crates/caligo-ffi/src/lib.rs | tests::reads | slow |\n",
            missing,
        ),
        ("", "", missing),
    ] {
        fixture.write(file, &format!("{block}{other}{line}"))?;
        fixture.write(
            "crates/caligo-ffi/src/checks_win.rs",
            "#[test]\nfn reads() {}\n",
        )?;
        fixture.write("docs/unsafe-ledger.md", &ledger(&in_module, reason))?;
        fixture.xtask(&["unsafe-ledger"])?.fails_with(rules);
    }
    fixture.delete("crates/caligo-ffi/src/checks_win.rs")?;
    let source = format!("{block}mod tests {{ #[test] fn reads() {{}} }}\n");
    fixture.write("docs/unsafe-ledger.md", &ledger(&in_module, ""))?;
    fixture.write(
        file,
        &format!("{source}#[path = \"raw.inc\"]\npub mod raw;\n"),
    )?;
    fixture
        .xtask(&["unsafe-ledger"])?
        .fails_with(&["hidden-source"]);
    fixture.write(file, &format!("{source}include!(\"raw.inc\");\n"))?;
    fixture
        .xtask(&["unsafe-ledger"])?
        .fails_with(&["hidden-source"]);

    fixture.write(file, &source)?;
    fixture.xtask(&["unsafe-ledger"])?.passes();
    Ok(())
}

fn dependencies(row: &str, exceptions: &str) -> String {
    format!(
        "## Crate graph\n\n| Crate | Normal dependencies | Development dependencies |\n|---|---|---|\n{GRAPH}\n\
         ## Locked crates\n\n| Crate | Version | Published | Locked | Yanked |\n|---|---|---|---|---|\n{row}\n\
         ## Hazmat features\n\n| Crate | Version | Enabled by | Reason |\n|---|---|---|---|\n\n\
         ## Policy exceptions\n\n| Kind | Subject | Expires | Reason |\n|---|---|---|---|\n{exceptions}\n"
    )
}

#[test]
fn selftest_deps_check() -> Checked {
    let _slot = slot()?;
    let fixture = Fixture::new("deps-check")?;
    let needs = format!("[dependencies]\n{CRATES_IO_CRATE}\n\n[workspace]\n");
    fixture.write("Cargo.toml", &package("a", FREE, &needs))?;
    fixture.write("src/lib.rs", "")?;
    fixture.write("fuzz/Cargo.toml", &package("b", FREE, "[workspace]\n"))?;
    fixture.write("fuzz/src/lib.rs", "")?;
    fixture.lock("Cargo.toml")?;
    fixture.lock("fuzz/Cargo.toml")?;
    let ignore = "[advisories]\nignore = [{ id = \"RUSTSEC-2000-0001\", reason = \"x\" }]\n";
    fixture.write("deny.toml", ignore)?;
    let page = "docs/deps.md";
    let row = "| subtle | 2.6.1 | 2024-06-01 | 2024-06-08 | no |\n";
    let exception = "| advisory | RUSTSEC-2000-0001 | 2999-01-01 | x |\n";
    fixture.write(page, &dependencies(row, exception))?;
    fixture.xtask(&["deps-check"])?.passes();

    let check = |page_text: &str, rule: &str| -> Checked {
        fixture.write(page, page_text)?;
        fixture.xtask(&["deps-check"])?.fails_with(&[rule]);
        Ok(())
    };
    check(&dependencies("", exception), "not-in-table")?;
    let extra = format!("{row}| gone | 1.0.0 | 2024-06-01 | 2024-06-08 | no |\n");
    check(&dependencies(&extra, exception), "not-in-table")?;
    let six_days = row.replace("2024-06-08", "2024-06-07");
    check(&dependencies(&six_days, exception), "too-young")?;
    let future = row.replace("2024-06-08", "2999-01-01");
    check(&dependencies(&future, exception), "too-young")?;
    let yanked = row.replace("| no |", "| yes |");
    check(&dependencies(&yanked, exception), "yanked")?;
    let expired = exception.replace("2999", "2020");
    check(&dependencies(row, &expired), "exception-expired")?;
    let forever = exception.replace("2999-01-01", "never");
    check(&dependencies(row, &forever), "exception-expired")?;
    check(&dependencies(row, ""), "exception-not-recorded")?;

    let hazmat = "[features]\nhazmat = []\n";
    let page_text = dependencies(row, exception);
    let gone = page_text.replace("| b | none | none |", "| b | none | subtle |");
    check(&gone, "crate-graph")?;
    fixture.write("odd/Cargo.toml", &package("odd", FREE, hazmat))?;
    fixture.write("odd/src/lib.rs", "")?;
    let odd = format!("{CRATES_IO_CRATE}\nodd = {{ path = \"odd\" }}");
    replace(&fixture, "Cargo.toml", CRATES_IO_CRATE, &odd)?;
    fixture.lock("Cargo.toml")?;
    check(&page_text, "crate-graph")?;
    let without_edge = page_text.replace("| a |", "| odd | none | none |\n| a |");
    check(&without_edge, "crate-graph")?;
    fixture
        .xtask(&["deps-check"])?
        .says("the normal dependency a -> odd");
    let with_edge = without_edge.replace("| subtle | none |", "| subtle, odd | none |");
    fixture.write(page, &with_edge)?;
    fixture.xtask(&["deps-check"])?.passes();

    let asks = "path = \"odd\", features = [\"hazmat\"]";
    replace(&fixture, "Cargo.toml", "path = \"odd\"", asks)?;
    fixture.lock("Cargo.toml")?;
    check(&with_edge, "hazmat")
}

#[test]
fn selftest_deps_check_lints() -> Checked {
    let _slot = slot()?;
    let fixture = Fixture::new("deps-check-lints")?;
    let names = [
        "caligo-crypto",
        "caligo-wire",
        "caligo-proto",
        "caligo-game",
    ];
    let four = "indexing_slicing = \"deny\"\narithmetic_side_effects = \"deny\"\n\
                cast_possible_truncation = \"deny\"\nas_conversions = \"deny\"\n";
    let manifest = |name: &str, lints: &str| {
        let table = format!("[lints.clippy]\nunwrap_used = \"deny\"\n{lints}");
        fixture.write(
            &format!("crates/{name}/Cargo.toml"),
            &package(name, FREE, &table),
        )
    };
    let workspace = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n";
    fixture.write("Cargo.toml", workspace)?;
    for name in names {
        manifest(name, four)?;
        fixture.write(&format!("crates/{name}/src/lib.rs"), "")?;
    }
    fixture.write("fuzz/Cargo.toml", &package("b", FREE, "[workspace]\n"))?;
    fixture.write("fuzz/src/lib.rs", "")?;
    fixture.lock("Cargo.toml")?;
    fixture.lock("fuzz/Cargo.toml")?;
    fixture.write("deny.toml", "")?;
    let rows: String = names
        .iter()
        .map(|name| format!("| {name} | none | none |\n"))
        .collect();
    let page = dependencies("", "").replace("| a | subtle | none |\n", &rows);
    fixture.write("docs/deps.md", &page)?;
    fixture.xtask(&["deps-check"])?.passes();
    let sum = "arithmetic_side_effects = \"deny\"\n";
    for name in ["caligo-proto", "caligo-game"] {
        manifest(name, sum)?;
    }
    fixture.xtask(&["deps-check"])?.passes();

    for name in names {
        let file = format!("crates/{name}/Cargo.toml");
        let whole = std::fs::read_to_string(fixture.root.join(&file))?;
        for planted in [
            package(name, FREE, ""),
            whole.replace(sum, ""),
            whole.replace(sum, "arithmetic_side_effects = \"allow\"\n"),
        ] {
            fixture.write(&file, &planted)?;
            let result = fixture.xtask(&["deps-check"])?;
            result.fails_with(&["lint-dropped"]);
            assert!(result.has(&file, "lint-dropped"));
        }
        fixture.write(&file, &whole)?;
    }
    for lint in [
        "indexing_slicing",
        "cast_possible_truncation",
        "as_conversions",
    ] {
        manifest(
            "caligo-wire",
            &four.replace(&format!("{lint} = \"deny\"\n"), ""),
        )?;
        let result = fixture.xtask(&["deps-check"])?;
        result.fails_with(&["lint-dropped"]);
        result.says(&format!("caligo-wire does not deny clippy::{lint}"));
    }
    Ok(())
}

#[test]
fn selftest_privacy_scan() -> Checked {
    let fixture = Fixture::new("privacy-scan")?;
    let address = private_address();
    let clean =
        "10.0.0.0/8 is private, 192.0.2.1 and a@example.org are not, 1.10.1.2.3 is a version";
    fixture.write("docs/a.md", clean)?;
    fixture.write(
        "crates/caligo-sim/topologies/a.toml",
        &format!("a = \"{address}\"\n"),
    )?;
    fixture.write(
        "bindings/a.asset",
        "  organizationId: \n  cloudProjectId:\n",
    )?;
    fixture.xtask(&["privacy-scan"])?.passes();
    let person = ["someone", "mail.org"].join("@");
    let home = ["", "home", "someone", "x"].join("/");
    for (file, text, rule) in [
        ("docs/b.md", address.clone(), "private-address"),
        ("vectors/external/b.txt", address.clone(), "private-address"),
        ("xtask/b.rs", format!("..{address}."), "private-address"),
        ("docs/b.md", person, "email"),
        ("docs/b.md", home, "home-path"),
        (
            "bindings/b.asset",
            "  organizationId: x\n".into(),
            "unity-cloud-id",
        ),
        (
            "bindings/b.json",
            "{\"cloudProjectId\": \"x\"}".into(),
            "unity-cloud-id",
        ),
        ("ops.md", "x".into(), "not-in-allowlist"),
    ] {
        fixture.write(file, &text)?;
        let result = fixture.xtask(&["privacy-scan"])?;
        result.fails_with(&[rule]);
        assert!(result.has(file, rule));
        fixture.delete(file)?;
    }
    Ok(())
}

fn denylist(fixture: &Fixture, text: &str) -> Checked {
    fixture.write("target/home/.config/caligo/denylist", text)
}

fn outgoing(fixture: &Fixture, revision: &str) -> Checked<common::Shown> {
    let home = fixture.root.join("target/home");
    fixture.xtask_with(
        &["privacy-scan", "--outgoing", revision],
        "",
        &[("HOME", &home)],
    )
}

#[test]
fn selftest_privacy_scan_outgoing_paths_and_messages() -> Checked {
    let fixture = Fixture::new("privacy-outgoing")?;
    denylist(&fixture, "unused\n")?;
    let address = private_address();
    outgoing(&fixture, "HEAD")?.passes();

    fixture.commit(&format!("Talk to {address}"))?;
    outgoing(&fixture, "HEAD")?.fails_with(&["private-address"]);
    fixture.git(&["reset", "--quiet", "--hard", "HEAD~1"])?;

    let topology = "crates/caligo-sim/topologies/a.toml";
    fixture.write(topology, &format!("a = \"{address}\"\n"))?;
    let published = fixture.commit("Add a topology")?;
    outgoing(&fixture, "HEAD")?.passes();
    fixture.git(&["update-ref", "refs/remotes/origin/main", &published])?;
    fixture.write("docs/n", &format!("a = \"{address}\"\n"))?;
    fixture.commit("Copy it")?;
    let result = outgoing(&fixture, "HEAD")?;
    result.fails_with(&["private-address"]);
    assert!(result.has("docs/n", "private-address"));
    Ok(())
}

#[test]
fn selftest_privacy_scan_allowlist() -> Checked {
    let fixture = Fixture::new("privacy-allowlist")?;
    denylist(&fixture, "unused\n")?;
    outgoing(&fixture, "HEAD")?.passes();
    fixture.write("ops.md", "x\n")?;
    fixture.write("design/a.md", "x\n")?;
    fixture.commit("Add private files")?;
    let planted = outgoing(&fixture, "HEAD")?;
    planted.fails_with(&["not-in-allowlist"]);
    assert!(planted.has("ops.md", "not-in-allowlist"));
    assert!(planted.has("design/a.md", "not-in-allowlist"));
    fixture.delete("ops.md")?;
    fixture.delete("design/a.md")?;
    fixture.commit("Remove them")?;
    let hidden = outgoing(&fixture, "HEAD")?;
    hidden.fails_with(&["not-in-allowlist"]);
    assert!(hidden.has("ops.md", "not-in-allowlist"));
    Ok(())
}

#[test]
fn selftest_privacy_scan_denylist() -> Checked {
    let fixture = Fixture::new("privacy-denylist")?;
    outgoing(&fixture, "HEAD")?.says("denylist cannot be read");
    denylist(&fixture, "")?;
    outgoing(&fixture, "HEAD")?.says("denylist is empty");
    denylist(&fixture, " \n\n")?;
    outgoing(&fixture, "HEAD")?.says("denylist is empty");
    denylist(&fixture, "\nHidden Name\n")?;
    outgoing(&fixture, "HEAD")?.passes();
    let start = fixture.git(&["rev-parse", "HEAD"])?;
    let quiet = |result: &common::Shown| {
        let all = format!("{}{}", result.stdout, result.stderr).to_lowercase();
        assert!(!all.contains("hidden name"), "{all}");
        assert!(all.contains("line 2 of the private denylist"), "{all}");
    };
    let back = || fixture.git(&["reset", "--quiet", "--hard", &start]);

    fixture.write("docs/a.md", "x\nby hidden NAME\n")?;
    fixture.commit("Add a page")?;
    fixture.delete("docs/a.md")?;
    fixture.commit("Remove it")?;
    let blob = outgoing(&fixture, "HEAD")?;
    blob.fails_with(&["denylist"]);
    assert!(blob.has("docs/a.md", "denylist"));
    quiet(&blob);
    back()?;

    fixture.write("docs/Hidden Name.md", "x\n")?;
    fixture.commit("Add a page")?;
    let path = outgoing(&fixture, "HEAD")?;
    path.fails_with(&["denylist"]);
    quiet(&path);
    back()?;

    fixture.commit("Thank Hidden Name")?;
    let message = outgoing(&fixture, "HEAD")?;
    message.fails_with(&["denylist"]);
    quiet(&message);
    back()?;

    let author = "Hidden Name <tester@example.org>";
    fixture.git(&[
        "commit",
        "--quiet",
        "--allow-empty",
        "-m",
        "x",
        "--author",
        author,
    ])?;
    let identity = outgoing(&fixture, "HEAD")?;
    identity.fails_with(&["denylist", "foreign-identity"]);
    quiet(&identity);
    back()?;

    fixture.git(&["tag", "-a", "v1", "-m", "For Hidden Name"])?;
    let tag = outgoing(&fixture, "v1")?;
    tag.fails_with(&["denylist"]);
    quiet(&tag);

    let armour = "-----BEGIN SSH SIGNATURE-----\nU1NIU0lH\n-----END SSH SIGNATURE-----\n";
    fixture.git(&["tag", "-a", "v2", "-m", &format!("Two\n\n{armour}")])?;
    outgoing(&fixture, "v2")?.passes();
    let address = private_address();
    for (name, message) in [
        (
            "v3",
            format!("x\n-----BEGIN A SIGNATURE-----\nFor Hidden Name {address}\n"),
        ),
        ("v4", format!("x\n{armour}For Hidden Name {address}\n")),
        (
            "v5",
            format!(
                "x\n{}",
                armour.replace("U1", &format!("For Hidden Name {address}\n"))
            ),
        ),
    ] {
        fixture.git(&["tag", "-a", name, "-m", &message])?;
        let after = outgoing(&fixture, name)?;
        after.fails_with(&["denylist", "private-address"]);
        quiet(&after);
    }
    Ok(())
}

#[test]
fn selftest_privacy_scan_pushed_refs() -> Checked {
    let fixture = Fixture::new("privacy-refs")?;
    denylist(&fixture, "hidden\n")?;
    let home = fixture.root.join("target/home");
    let push = |stdin: &str| {
        fixture.xtask_with(&["privacy-scan", "--outgoing"], stdin, &[("HOME", &home)])
    };
    let start = fixture.git(&["rev-parse", "HEAD"])?;
    fixture.write("ops.md", "x\n")?;
    let bad = fixture.commit("Add a private file")?;
    let zero = "0".repeat(40);
    push("")?.says("nothing to scan");
    push("refs/heads/main\n")?.says("not a pushed ref");
    push(&format!("refs/heads/main {bad} refs/heads/main {start}\n"))?
        .fails_with(&["not-in-allowlist"]);
    push(&format!("refs/heads/main {bad} refs/heads/main {zero}\n"))?
        .fails_with(&["not-in-allowlist"]);
    push(&format!("refs/heads/main {start} refs/heads/main {zero}\n"))?.passes();
    push(&format!(
        "refs/heads/main {start} refs/heads/hidden {zero}\n"
    ))?
    .fails_with(&["denylist"]);
    push(&format!("(delete) {zero} refs/heads/main {start}\n"))?.passes();
    Ok(())
}

#[test]
fn selftest_publish_docs() -> Checked {
    let fixture = Fixture::new("publish-docs")?;
    let home = fixture.root.join("target/home");
    let publish = || fixture.xtask_with(&["publish-docs"], "", &[("HOME", &home)]);
    fixture.write("design/a.md", "x\n")?;
    publish()?.says("denylist cannot be read");
    denylist(&fixture, "hidden name\nname of\n")?;
    let address = private_address();
    let text = format!(
        "By Hidden Name of {address}, 10.0.0.0/8, {}.\n",
        ["a", "b.org"].join("@")
    );
    fixture.write("design/a.md", &text)?;
    fixture.write("design/retired/b.md", "x\n")?;
    fixture.write("docs/design/old.md", "x\n")?;
    publish()?.passes();
    let page = std::fs::read_to_string(fixture.root.join("docs/design/a.md"))?;
    assert_eq!(page, "By [private] [private], 10.0.0.0/8, [private].\n");
    assert!(!fixture.root.join("docs/design/old.md").exists());
    assert!(!fixture.root.join("docs/design/b.md").exists());

    fixture.delete("docs/design/a.md")?;
    fixture.write("design/hidden name.md", "x\n")?;
    publish()?.says("a file name in design/ matches");
    assert!(!fixture.root.join("docs/design/a.md").exists());
    fixture.delete("design/hidden name.md")?;
    fixture.delete("design/a.md")?;
    publish()?.says("no .md file");
    Ok(())
}

#[test]
fn selftest_models_check() -> Checked {
    let fixture = Fixture::new("models-check")?;
    let expected = "[tamarin]\nlemmas = [\"secrecy\", \"live\"]\n\
                    [proverif]\nqueries = [\"not attacker(k[])\"]\n";
    fixture.write("models/expected/a.toml", expected)?;
    let check = |log: &str| -> Checked<common::Shown> {
        fixture.write("a.log", log)?;
        fixture.xtask(&["models-check", "--model", "a", "--log", "a.log"])
    };
    let tamarin = "summary of summaries:\n\nanalyzed: a.spthy\n\n  \
                   secrecy (all-traces): verified (5 steps)\n  live (exists-trace): verified (3 steps)\n";
    check(tamarin)?.passes();
    for (from, to) in [
        (
            "secrecy (all-traces): verified (5",
            "secrecy (all-traces): falsified - found trace (5",
        ),
        (
            "secrecy (all-traces): verified (5",
            "secrecy (all-traces): analysis incomplete (5",
        ),
        ("  live (exists-trace): verified (3 steps)\n", ""),
    ] {
        check(&tamarin.replace(from, to))?.fails_with(&["not-proved"]);
    }
    check(&format!(
        "{tamarin}  more (all-traces): verified (1 steps)\n"
    ))?
    .fails_with(&["not-listed"]);
    check(&format!(
        "{tamarin}  WARNING: 1 wellformedness check failed!\n"
    ))?
    .fails_with(&["not-well-formed"]);

    check("RESULT not attacker(k[]) is true.\n")?.passes();
    check("RESULT not attacker(k[]) is false.\n")?.fails_with(&["not-proved"]);
    check("RESULT not attacker(k[]) cannot be proved.\n")?.fails_with(&["not-proved"]);
    check("RESULT not attacker(j[]) is true.\n")?.fails_with(&["not-proved", "not-listed"]);
    check("")?.says("not the output of one run");
    fixture.write("models/expected/a.toml", "[proverif]\nqueries = []\n")?;
    check("RESULT not attacker(k[]) is true.\n")?.says("lists nothing");
    check(tamarin)?.says("expects nothing from the tool");
    Ok(())
}

#[test]
fn selftest_fuzz_smoke() -> Checked {
    let _slot = slot()?;
    let fixture = Fixture::new("fuzz-smoke")?;
    let good = "#![no_main]\nlibfuzzer_sys::fuzz_target!(|_data: &[u8]| {});\n";
    let bins: String = ["good", "bad", "idle"]
        .iter()
        .map(|name| format!("[[bin]]\nname = \"{name}\"\npath = \"fuzz_targets/{name}.rs\"\n\n"))
        .collect();
    let rest = format!(
        "[package.metadata]\ncargo-fuzz = true\n\n[workspace]\n\n[dependencies]\n\
         libfuzzer-sys = {{ version = \"=0.4.13\", default-features = false, features = [\"link_libfuzzer\"] }}\n\n{bins}"
    );
    fixture.write(
        "Cargo.toml",
        &package("a", FREE, "[workspace]\nexclude = [\"fuzz\"]\n"),
    )?;
    fixture.write("src/lib.rs", "")?;
    fixture.write("fuzz/Cargo.toml", &package("caligo-fuzz", FREE, &rest))?;
    fixture.write("fuzz/fuzz_targets/good.rs", good)?;
    let bad = good.replace("{});", "assert!(_data.len() < 2));");
    fixture.write("fuzz/fuzz_targets/bad.rs", &bad)?;
    fixture.write("fuzz/fuzz_targets/idle.rs", "fn main() {}\n")?;
    fixture.lock("fuzz/Cargo.toml")?;
    let shared = Path::new(env!("CARGO_TARGET_TMPDIR")).join("selftest-fuzz");
    let smoke = |target: &str| {
        let args = ["fuzz-smoke", "--secs", "1", target];
        fixture.xtask_with(&args, "", &[("CARGO_TARGET_DIR", &shared)])
    };
    smoke("good")?.passes();
    let crash = smoke("bad")?;
    crash.fails_with(&["fuzz-crash"]);
    crash.says("crashed on");
    smoke("idle")?.fails_with(&["fuzz-crash"]);
    smoke("gone")?.says("no fuzz target gone; there are good, bad, idle");
    Ok(())
}

#[test]
fn selftest_named_tests() -> Checked {
    let _slot = slot()?;
    let fixture = Fixture::new("named-tests")?;
    fixture.write("Cargo.toml", &package("a", FREE, "[workspace]\n"))?;
    let tests = "#[test]\nfn runs() {}\n#[test]\n#[ignore]\nfn sleeps() {}\n";
    fixture.write("src/lib.rs", "")?;
    fixture.write("tests/a.rs", tests)?;
    fixture.lock("Cargo.toml")?;
    fixture.xtask(&["named-tests", "a", "runs"])?.passes();
    fixture
        .xtask(&["named-tests", "a", "runs", "gone"])?
        .fails_with(&["no-such-test"]);
    fixture
        .xtask(&["named-tests", "a", "uns"])?
        .fails_with(&["no-such-test"]);
    fixture
        .xtask(&["named-tests", "a", "runs", "sleeps"])?
        .fails_with(&["only-ignored"]);
    fixture.xtask(&["named-tests", "a"])?.says("usage");
    Ok(())
}

#[test]
fn selftest_ci() -> Checked {
    let _slot = slot()?;
    let fixture = Fixture::new("ci")?;
    fixture.write("Cargo.toml", &package("a", FREE, "[workspace]\n"))?;
    fixture.write("src/lib.rs", "pub fn a( ) {}\n")?;
    fixture.write("checks/baseline.json", "[]\n")?;
    fixture.write(
        "fuzz/Cargo.toml",
        &package("caligo-fuzz", FREE, "[workspace]\n"),
    )?;
    fixture.write("fuzz/src/lib.rs", "")?;
    fixture.lock("Cargo.toml")?;
    fixture.lock("fuzz/Cargo.toml")?;
    let result = fixture.xtask(&["ci"])?;
    assert_eq!(result.code, Some(2), "{}", result.stdout);
    assert!(result.has("src/lib.rs", "fmt"), "{}", result.stderr);
    for step in [
        "fmt",
        "clippy",
        "nextest",
        "deny",
        "ast-grep",
        "sdk-audit",
        "unsafe-ledger",
        "comment-scan",
        "deps-check",
        "privacy-scan",
        "notices",
        "fuzz-smoke",
    ] {
        let verdicts = result.stdout.lines().filter(|line| {
            *line == format!("ci: pass {step}") || *line == format!("ci: FAIL {step}")
        });
        assert_eq!(verdicts.count(), 1, "{step}: {}", result.stdout);
    }
    assert!(result.stdout.contains("ci: FAIL fmt"));
    assert!(result.stdout.contains("ci: pass comment-scan"));
    assert!(!result.stdout.contains("miri"));

    fixture.write("src/main.rs", "#[cfg(any())]\nmod x;\nfn main() {}\n")?;
    fixture.write("src/x.rs", "fn (\n")?;
    let blob = fixture.git(&["hash-object", "src/lib.rs"])?;
    let entry =
        format!("[{{ \"rule\": \"fmt\", \"file\": \"src/lib.rs\", \"blob\": \"{blob}\" }}]\n");
    fixture.write("checks/baseline.json", &entry)?;
    let unparsed = fixture.xtask(&["ci"])?;
    assert!(
        unparsed.stdout.contains("ci: FAIL fmt"),
        "{}",
        unparsed.stdout
    );
    unparsed.says("cargo fmt failed");
    fixture.write("src/x.rs", "fn b() {}\n")?;
    fixture.write("fuzz/src/lib.rs", "fn c() {}\n")?;
    let accepted = fixture.xtask(&["ci"])?;
    assert!(
        accepted.stdout.contains("ci: pass fmt"),
        "{}",
        accepted.stderr
    );
    Ok(())
}

#[test]
fn stubs_never_pass() -> Checked {
    let fixture = Fixture::new("stubs")?;
    for (args, owner) in [
        (&["bindings"][..], "P2-T2"),
        (&["unity-test"], "P2-T2"),
        (&["sim", "run"], "P2-T5"),
        (&["consensus"], "P3-T1"),
        (&["testnet-vm", "deploy"], "P3-T2"),
        (&["testnet-vm", "soak", "start"], "P5-T4"),
        (&["harness"], "P4-G4"),
        (&["coverage"], "P5-T3"),
    ] {
        fixture
            .xtask(args)?
            .says(&format!("not built yet, owned by {owner}"));
    }
    fixture.xtask(&["gone"])?.says("the commands are");
    fixture.xtask(&[])?.says("the commands are");
    Ok(())
}
