#![doc = include_str!("../README.md")]
#[cfg(panic = "abort")]
compile_error!("caligo-ffi needs panic = \"unwind\"");
