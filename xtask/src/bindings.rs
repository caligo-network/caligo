use crate::report::{Failure, Outcome};

pub fn run(_args: &[String]) -> Outcome {
    Err(Failure::NotBuilt {
        command: "bindings",
        owner: "P2-T2",
    })
}
