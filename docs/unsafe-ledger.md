# Unsafe ledger

Every unsafe block of `caligo-ffi` has one row here, and every test that Miri skips has one row in the second table. `scripts/xc xtask unsafe-ledger` compares both tables with the code. A block outside a function has `-` as its function. A test is named by its full path as Miri prints it, such as `tests::reads`, and only one file may have a test of that path. `scripts/xc xtask ci --merge` runs Miri and fails on every row of the first table whose test Miri did not report as ok.

## Unsafe blocks

| File | Function | Invariant | Miri test |
|---|---|---|---|

## Tests Miri does not run

| File | Test | Reason |
|---|---|---|
