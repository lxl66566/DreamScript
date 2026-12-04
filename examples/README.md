# Examples

Runnable programs, one surface each, all gated end to end by `crates/ds-cli/tests/examples.rs`; the script examples run with `ds run examples/<name>.ds`, the one exception being `pub_import.ds` — a package entry over a staged dep chain (the gate stages it; a plain script run declares no deps and binds nothing).

## Language core

- `hello.ds` — the minimal program: a greeting and an interpolation hole.
- `fib.ds` — naive recursion beside its tail-recursive variant, the 10^6-deep tail run completing on the constant stack.
- `lists.ds` — list literals, the `list[t]()` empty constructor, the checked read through `.ok`/`.err`, and the ambient generic `len`.
- `strings.ds` — the printable primitives converting through the interpolation boundary.
- `tuples.ds` — anonymous frame-span tuples with destructuring in bindings and match arms.
- `patterns.ds` — the match surfaces: struct, enum-case, nested struct, guard, and tuple patterns.
- `mutation.ds` — rebindable `var` locals, UFCS method calls, the counted loop, and the fallible `parse_int` extraction through `.err`.
- `containers.ds` — the container closes over CALLG dispatch: cons, tail, collect, the checked first, and max over both numeric instances.
- `ordering.ds` — the derived `ord` sorting records field by field beside `sort_by`'s written comparator, both answering fresh lists while the input keeps its order.
- `records_lists.ds` — a record-element list over the native result span: the push/get members, `.ok`/`.err` extraction, and field projection out of the element.
- `script_entry.ds` — top-level statements folding into a synthesized `main` beside pure declarations, an early return ending the run.
- `schema.ds` — the comptime witness: functions running at compile time over declared fields and enum cases, their answers embedded as literals.

## Callables and generics

- `callables.ds` — named fns and capturing closures through fn-typed parameters, fn-typed returns as factories, trailing blocks, and fn collections over the scalar callable words.
- `combinators.ds` — map, filter, and reduce staging their lambda as one Fn word and reentering the dispatcher per element; the list pair (zip, enumerate) at the member tier over the member's own generic clause.
- `slices.ds` — the @std slice pair (take, drop) clamping at the list's bounds through the bare and UFCS spellings, and flatten composing the flat_map spelling over map's hosted lambda (the fn-typed parameter's list return stays unsolved at B2), the fluent spelling chaining the pair through a dot-call's receiver.
- `generic_dispatch.ds` — transitive evidence: `impl[t: shows] tells for list[t]` lowers once and the concrete site stages the serving body's whole evidence area.
- `generic_values.ds` — a user generic struct and enum through their applications: construction, field reads, a `var` re-store, the single-case application's tagless layout widening and narrowing through a union, and a struct-shaped case payload filled by name.
- `trait_defaults.ds` — defaulted parameters across every call spelling, the trait the member default's single authority and the impl block its inherent member's.

## JSON derive families

- `json.ds` — a round trip over the json face (the @std json member's source, composed back for every script session): parse_json, the from_json/to_json derives over a struct and an enum, absent optionals, and the parse_err rows.
- `json_width.ds` — the width-scalar fields through both derive families: byte and u32 as json numbers, char as a one-character json string, bytes as a json array of numbers, with range-edge and failure rows.

## Errors

- `error_box.ds` — the @std open error box: `box_err.of` converting a concrete failure member inside `map_err`, `?` carrying the box member out of a domain fn unchanged, and the boundary reading the message and the payload's class.

## Bytes

- `bytes.ds` — the bytes face: bytes_of, show, len, the checked byte_at, content `==`, the utf8 bridges, and the show derive over a bytes part.

## Concurrency

- `race.ds` — the @std `firstof`/`interleave` race members over the thunk list: a caller-built thunk list racing through the bounded channel, the arrival-order answers after the join-all boundary, and the `sum` fold over reduce's hosted callable.
- `nursery.ds` — spawn fan-out inside a nursery: the ordered join, the first failure cancelling the in-flight sibling, and the child error unioning out at the boundary.

## Packages

- `pub_import.ds` — the re-export chain's consumer: the middle package's pub import row joins the origin's callable, const, and struct onto its export surface (the aliased spelling included), the entry selecting them beside the middle's own member through one import row; a chain needs declared deps, so the run is a package entry over the staged tree (a plain script run declares no deps and binds nothing).

## Files and net

- `files.ds` — a write/read round trip through the file-IO natives, every fallible leg answering the `io_err` union (the write narrowed through `is`, the read handled through `.err`, the size and the existence probe extracted through `?`); the file lands under the OS temp directory and the closing remove leaves nothing behind.
- `io.ds` — the IO faces narrowed before use: the write-only `open_write` handle (write_exact/flush, the read back through a fresh open_file with seek/read_exact), the `http_get` response record behind `is` (`const r = http_get(url)?` refuses over the struct member with DS4009; with `--args <url>` the run prints status, header count, and body length), and the net handle's `send_bytes`/`recv_bytes` round against a local echo port (the second `--args` value).
- `net.ds` — a TCP client flow over the linear net_handle: connect, send/recv, close — skipped with instructions and exit 0 when no port is staged with `--args`.
