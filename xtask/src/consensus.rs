use crate::report::{Failure, Outcome};

pub fn run(_args: &[String]) -> Outcome {
    Err(Failure::NotBuilt {
        command: "consensus",
        owner: "P3-T1",
    })
}
