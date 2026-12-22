# Unsafe ledger

Every unsafe block of `caligo-ffi` has one row here, and every test that Miri skips has one row in the second table. `scripts/xc xtask unsafe-ledger` compares both tables with the code. A block outside a function has `-` as its function.

## Unsafe blocks

| File | Function | Invariant | Miri test |
|---|---|---|---|

## Tests Miri does not run

| File | Test | Reason |
|---|---|---|
