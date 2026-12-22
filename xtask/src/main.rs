mod bindings;
mod check_edit;
mod ci;
mod comment_scan;
mod consensus;
mod coverage;
mod deps_check;
mod fuzz_smoke;
mod harness;
mod lexer;
mod models_check;
mod named_tests;
mod notices;
mod privacy_scan;
mod publish_docs;
mod report;
mod sdk_audit;
mod sim;
mod soak;
mod tables;
mod testnet_vm;
mod tools;
mod unity;
mod unsafe_ledger;

use report::{Failure, Outcome};
use std::process::ExitCode;

const COMMANDS: &str = "ci sdk-audit unsafe-ledger comment-scan deps-check fuzz-smoke check-edit \
privacy-scan publish-docs notices models-check named-tests bindings unity-test sim consensus \
testnet-vm harness coverage";

fn main() -> ExitCode {
    let args: Option<Vec<String>> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().ok())
        .collect();
    let result = match args.as_deref() {
        Some([command, rest @ ..]) => dispatch(command, rest),
        _ => Err(unknown()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            report::print(&failure);
            ExitCode::from(report::code(&failure))
        }
    }
}

fn unknown() -> Failure {
    Failure::Usage(format!(
        "usage: xtask <command> [args]; the commands are {COMMANDS}"
    ))
}

fn dispatch(command: &str, args: &[String]) -> Outcome {
    match command {
        "ci" => ci::run(args),
        "sdk-audit" => sdk_audit::run(args),
        "unsafe-ledger" => unsafe_ledger::run(args),
        "comment-scan" => comment_scan::run(args),
        "deps-check" => deps_check::run(args),
        "fuzz-smoke" => fuzz_smoke::run(args),
        "check-edit" => check_edit::run(args),
        "privacy-scan" => privacy_scan::run(args),
        "publish-docs" => publish_docs::run(args),
        "notices" => notices::run(args),
        "models-check" => models_check::run(args),
        "named-tests" => named_tests::run(args),
        "bindings" => bindings::run(args),
        "unity-test" => unity::run(args),
        "sim" => sim::run(args),
        "consensus" => consensus::run(args),
        "testnet-vm" => testnet_vm::run(args),
        "harness" => harness::run(args),
        "coverage" => coverage::run(args),
        _ => Err(unknown()),
    }
}
