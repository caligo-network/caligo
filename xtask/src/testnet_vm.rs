use crate::report::{Failure, Outcome};
use crate::soak;

pub fn run(args: &[String]) -> Outcome {
    match args {
        [first, rest @ ..] if first == "soak" => soak::run(rest),
        _ => Err(Failure::NotBuilt {
            command: "testnet-vm",
            owner: "P3-T2",
        }),
    }
}
