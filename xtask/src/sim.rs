use crate::report::{Failure, Outcome};

pub fn run(_args: &[String]) -> Outcome {
    Err(Failure::NotBuilt {
        command: "sim",
        owner: "P2-T5",
    })
}
