use crate::report::{Failure, Outcome};

pub fn run(_args: &[String]) -> Outcome {
    Err(Failure::NotBuilt {
        command: "testnet-vm soak",
        owner: "P5-T4",
    })
}
