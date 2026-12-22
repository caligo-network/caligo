# Vector file format

Version 1 of the JSON format for all of Caligo's own test vectors. A file holds the vectors of one operation: a list of cases, each with a name, inputs, the expected result, and the outputs.

## Example

```json
{
  "schema": "caligo-vector-v1",
  "operation": "tlv_decode",
  "spec": "docs/spec/wire.md#tlv",
  "source": "written by hand from the specification",
  "vectors": [
    {
      "name": "two items, the second unknown and optional",
      "inputs": { "blob": "0100010002003c8002000107", "known_types": ["0001"] },
      "result": "ok",
      "outputs": { "types": ["0001"], "values": ["003c"] }
    },
    {
      "name": "types not ascending",
      "inputs": { "blob": "010002000000010000", "known_types": ["0001", "0002"] },
      "result": "refused",
      "reason": "type_order",
      "outputs": {}
    }
  ]
}
```

## File

The file is one JSON object (RFC 8259) in UTF-8 without a byte order mark. It has exactly these members, all required:

| Member | Type | Content |
|---|---|---|
| `schema` | string | `caligo-vector-v1` |
| `operation` | string | what is tested, in lower case with underscores: `[a-z0-9_]+`. The specification or the crate's README says which inputs and outputs it has |
| `spec` | string | the file and heading that define the operation, as a path from the repository root and an anchor |
| `source` | string | where the values come from, see below |
| `vectors` | array | one or more vectors |

**Source.** One sentence that lets a reader judge how far to trust the values and, where possible, make them again. It names one of these:
- a publication, with its section or table, for values taken from it;
- a program with its version, and the commit or command, for values that were computed;
- "written by hand from the specification", for values that no program made.

If vectors in one file have different sources, a vector may have its own `source`, which replaces that of the file.

## Vector

| Member | Type | Required | Content |
|---|---|---|---|
| `name` | string | yes | what is special about this case, unique in the file |
| `inputs` | object | yes | at least one named value |
| `result` | string | yes | `ok` or `refused` |
| `reason` | string | if and only if `refused` | which rule refuses it: `[a-z0-9_]+` |
| `outputs` | object | yes | named values; empty if and only if the result is `refused` or the operation only accepts |
| `source` | string | no | replaces the source of the file |

- `refused` means that the operation returned an error and had no other effect.
- A refused vector breaks one rule only. Where the specification fixes the order of checks, the reason is that of the first check that fails.
- All vectors of a file have the same input names. All its `ok` vectors have the same output names.

A reader refuses a file with a member that is not listed here, a member that is missing, or a member name that occurs twice in one object. There are no comments; anything worth saying goes into `name`, `source` or the README beside the file.

## Values

Every value in `inputs` and `outputs` is bytes. JSON numbers, booleans and null do not occur, because programs differ in how they read them. A value has one of three forms:

| Form | JSON | Meaning |
|---|---|---|
| bytes | string | lower-case hexadecimal, two digits per byte, no prefix and no spaces; `""` is the empty byte string |
| run | object with exactly `byte` and `count` | the byte `byte` (two hexadecimal digits) repeated `count` times; `count` is the count as a `u32` in 8 hexadecimal digits, from `00000001` to `01000000` |
| list | array | zero or more values of the first two forms, in order |

A list does not contain a list. A reader builds a run only up to its limit of 16,777,216 bytes.

Everything else is written as bytes in these ways:

| Kind | Written as |
|---|---|
| integer | big-endian in the width the specification gives it: a `u16` 60 is `003c`, also where a protocol uses another byte order |
| truth value | `01` or `00` |
| text, labels | the UTF-8 bytes |
| address | 16 bytes, IPv4 mapped; with a port 18 bytes (`docs/spec/wire.md#conventions`) |
| random value drawn by the operation | an input, so that the result is fixed |
| optional value that is absent | the empty list `[]` |

An operation that draws random values must have a form for tests that takes them as inputs. That form is not reachable from a release build.

## File names

The path is `vectors/<folder>/<operation or group>.json`, in lower case with hyphens, for example `vectors/game/ro-chunks.json`. A new version of a format gets a new file whose name ends in its version, for example `client-initial-v1.json`. A file has at most 4 MiB. Long constant inputs use the run form to stay below that.

## Layout of the text

Two-space indentation, a line feed at the end of the file, and members in the order of the tables above. This has no effect on the meaning. It keeps changes readable.

## Changing this format

Readers know one value of `schema`. A change that an existing reader would misread or refuse gets a new value, `caligo-vector-v2`, and all files move to it in the same change.
