# DreamScript in one short tutorial

DreamScript is a general-purpose interpreted language with static set-theoretic types, affine-by-default values, guaranteed tail calls, reference-counted memory with a bounded cycle collector, and optional JIT tiers. This file is the whole surface, the explainability budget in one tutorial.

Run examples with `ds run file.ds`; top-level statements are legal only in a script's entry file (see Modules and script mode).

## Values and bindings

A binding is `const` (the default, immutable) or `var` (a rebindable local); rebinding swaps the value the name holds, and in-place change is the separate mutation channel (see Linearity).

```ts
const name = "dreamscript"   // immutable, type inferred as string
fn count_up() -> int {
  var count = 0              // a rebindable local
  count = count + 1          // rebinding, not mutation
  count
}
```

`int` is 64-bit signed and `float` 64-bit IEEE, both raw in slots; literals take separators and radix prefixes (`1_000_000`, `0xff`, `0b1010`, `0o777`), and a width suffix (`42u32`) names a declared type, so an undeclared width refuses and a suffixed literal itself refuses at lowering. Overflow and division by zero trap (`1 / 0` panics), while floats never trap (`1.0 / 0.0` is `+inf`). Wrapping is explicit (`+%`, `*%`, `-%a`); the declared widths `byte` and `u32` cross through the checked bridges `byte_of`/`u32_of` (the word or none, `int_of_byte`/`int_of_u32` reading back), with `u32.of(x)` the trapping conversion (bare `u32(x)` refuses under the F9 namespace priority). `<<`, `>>` shift arithmetically, `&`, `^`, `|` are total, and a shift amount at or past 64 or below zero traps.

The seeded PRNG is an @std member set over the wrapping ops: the stream state is one int the caller threads — `rand(seed)` the draw following a seed, `rand_next(seed)` the pure state step, `rand_seed()` a fresh state stepped from the wall clock.

The float face is the ambient math family on the float's own member tier (`x.sqrt()`, `x.sin()`, `x.cos()`, `y.atan2(x)`, `x.floor()`, `x.ceil()`, `x.pow(e)`, `x.abs()` beside the int pair, `x.round()`, `x.trunc()`, `x.ln()`, `x.exp()`, `x.tan()` — f64 throughout, total by construction: a negative `x.sqrt()` or `x.ln()` answers NaN, `x.ln()` over 0.0 answers `-inf`, an infinite operand answers itself) with the ordering pair on the float's own member tier — `x.max(y)` and `x.min(y)` through the dot call, the comparison's partial order answering a NaN first operand as the poisoned result and a NaN second operand as the other side; the flat `max`/`min` names are the int pair's (@std members), and a generic ord-routed pair rides the later linked-surface rounds. `str` and `show` of a float spell the literal-preserving shortest round-tripping decimal — the fraction dot always present (`2.0` prints `2.0`), the exponent form past the fixed band (decimal exponent >= 16 or <= -5), `nan`/`inf`/`-inf` lowercase — so `str(x)` reads back as the same float through `parse_float`.

```ts
var s = rand_seed()               // a fresh stream state from the wall clock
const first = rand(s)             // the draw following a seed
s = rand_next(s)                  // the state step the caller threads
println("draws differ ${rand(s) != first}")
```

Strings are immutable UTF-8 with escapes `\n \t \r \\ \" \' \$ \0 \u{...}`; raw `r"..."` and nestable `r#"..."#` take no escapes and cover multiline needs. `'x'` is a Unicode scalar char and `b'x'` a byte (`\u{..}` spelling 0-255, while a raw non-ASCII byte char refuses); `code_of(c)` reads the char's scalar, and checked `char_of(code)` answers `string | none` (one scalar, a codepoint's UTF-8 bytes not being expressible in ds source). Interpolation is string-only: `"$x"` and `"${e}"` desugar to `str(e)` for a printable primitive (`int`, `float`, `bool`, `char`, `byte`, `string`) or a `show` carrier staged at its own span, a union receiver through its covering impls; a union or optional operand without covering `show` is an error. The two text faces split: `str` of a string and the interpolation stay the raw text, while `show` of a string renders the quoted, escaped spelling — and every derived show's string part rides that quoted face beside the float's dotted form, so a rendered record never splices raw newlines into its structure.

```ts
const who = "ada"
const tries = 3
const msg = "hi $who, next attempt ${tries + 1}"   // both hole spellings
const path = r"C:\root\tmp"                        // raw: no escapes
const first = 'x'                                  // char (b'x' is a byte)
```

Equality is one structural `==` over all data, never overloadable; no `===` exists. Floats compare bit-structurally (`nan == nan` is `true`), function comparison is rejected statically, and mutable cells and `~Copyable` resources compare by identity.

## Types are sets

Declarations are nominal: every `tag`, `struct`, and `enum` has identity. Types are sets — unions `a | b`, intersections `a & b`, differences `a - b` over nominal atoms — where an intersection keeps the most precise member's layout and a difference erases entirely. `never` is the bottom type: the ambient zero-case enum, the empty set of the algebra, absorbed by every union it joins and the return type of a call that yields no value. Aliases never declare cases; payload cases live only in enum blocks.

```ts refuses
struct bad_port { got: int }
struct page { url: string, body: string }
struct user { name: string, age: int }
enum parse_error { bad_number(string), missing_field(string) }
type entry = map[string, string]
```

The ambient predeclares the fallible-read taxonomy — `io_err` and `net_err` as declaration-keyed enums whose cases are the failure classes (`io_err { not_found { path: string }, permission_denied { path: string }, already_exists { path: string }, timed_out, unexpected_eof, io_other { msg: string } }`, the path classes carrying the path they failed on and the OS message string riding the `*_other` floors alone), `parse_err` carrying its position payload, `utf8_err` one bare tag — beside `none` and the `json` family; redeclaring one is a duplicate-definition error.

Construction is fixed per declaration: structs brace form only, enum cases call form only, unit tags bare, cross-spellings checker errors, struct braces support punning, and a case payload fills its fields by name after the positional ones (`loud(volume: 3)`), the one named-argument position the surface has.

```ts
struct page { url: string, body: string }
enum parse_error { bad_number(string), missing_field(string) }
enum tone { loud { volume: int }, quiet }

none                                       // unit tag: bare
bad_number("nan")                          // enum case: call form only
page { url: "https://ds.dev", body: "" }   // struct: brace form only
const url = "https://ds.dev"
const home = page { url, body: "" }        // punning: the field fills from the local
const level = loud(volume: 3)              // a case payload fills its fields by name
```

`T?` is exactly `T | none`, legal in every annotation position; `none` is an ordinary unit tag, so optionals, error unions, and enums share one mechanism (narrowing, matching, one extraction family), and no `?.` exists. A lone unit tag spells one Tag word in every value position (a struct field, a tuple element, a case payload), while a field or payload slot whose written type is `none` alone refuses at its own span (DS2042: the absent member, never a field's whole type), `t | none` and `t?` agreeing as field spellings.

Narrowing is `is`, Kotlin-shaped and never identity comparison, its right side a type expression, so `|` and `&` are legal there; refinement narrows monotonically through `is` tests, none tests, and match arms, resetting at assignment.

```ts refuses
struct bad_port { got: int }
tag doc_null
struct doc_num { value: int }
struct doc_obj { fields: map[string, doc] }
type doc = doc_null | doc_num | doc_obj

fn port_of(j: doc) -> int | none | bad_port {
  if j is doc_obj {
    const pv = j.fields.get("port")            // inferred: doc | none
    if pv is doc_num && pv.value >= 1 && pv.value <= 65535 { pv.value }
    else { bad_port { got: -1 } }
  } else {
    none
  }
}
```

Constructors (brace forms, bare tags, generic applications like `list[page]()`) live in the type namespace, functions in the value namespace: a struct `map` and a function `map` coexist, and a call-form name in both is an ambiguity error.

Lists and tuples: `[1, 2, 3]` is a `list[int]` literal and `list[page]()` the empty mutable collection; map literals are deferred, maps building by calls, and union values ride the map value channel (the ambient's `json_object` is exactly one). Maps carry no iteration of their own; `m.keys()` answers the entry-order key list. Ad-hoc aggregates are anonymous tuples (`("host", 8080)`), destructuring in bindings and patterns.

## Functions

`fn` is the only named-function declaration — at top level, as a trait/impl member, and inside any block, the name in scope inside its own body, so recursion is direct. Parameters are `name: t`, returns `-> t`, and union returns parse as `-> a | b`. The body's final expression is the return value, `return e` exits early, `()` is the unit type, and a function returning nothing may omit the annotation. Signatures are required on top-level and public definitions; locals, lambdas, and match arms are inferred. A block-local `fn` binds its name from the declaration to the block's end (a use before it or past the block is an unknown name), requires a written return type, and takes its captures from the lambda rules, so a captured `var` moves like any lambda's capture. Anonymous functions are const-arrow lambdas, the only other function spelling, named by a binding inside any block; top level names functions with `fn` only.

Functions are values end to end: a named fn binds and passes like any value, `fn(t) -> r` names a fn type in either position, and any callable (named fn, lambda, capturing closure) inhabits the slot with one call spelling. The capture is affine: a lambda capturing a `var` binding moves the binding into the closure, so a later use in the enclosing scope refuses with the two-span move error (DS3001), while read-only captures keep the copy spellings. `cell[t](init)` is the same-fiber shared cell: a `const` binder copies the handle into every capturing closure, so two closures share one counter with no move error, while `c.get()` copies the held value out and `c.set(x)` replaces it in place; assignment to the cell binding, a `mut` window over it, and a cross-fiber carry (`spawn` capture, channel payload) refuse. The payload is `Copyable`. A fn-typed return builds factories: `(k: int) => (x: int) => x + k`.

```ts
fn apply(f: fn(int) -> int, v: int) -> int { f(v) }
fn inc(x: int) -> int { x + 1 }

const k = 10
const g = inc                            // a named fn binds like any value
const a = apply(g, 4)
const b = {
  const double = (x: int) => x * 2       // a lambda named by a binding inside a block
  apply(double, 4)
}
const c = apply((x: int) => x * k, 4)    // a capturing closure fills the same slot
const raised = [1, 2].map(inc)           // one combinator parameter, every callable
```

```ts refuses
var hits = 0
const counted = {
  const bump = () => { hits = hits + 1 }   // capturing the var moves it into the closure
  bump()
  bump()
  hits                                     // a later use in this scope now refuses (DS3001): the closure owns the binding
}
```

UFCS is universal: `x.f(a)` desugars to `f(x, a)` for any first-argument function — free functions first, then trait methods, `trait::f(x)` the escape hatch, true ambiguity a compile error. A free function whose first parameter cannot take the receiver's type never takes the call, so a same-named free function and a member coexist over disjoint receivers. Capability parameters are named and excluded from the dot position: `println(io, msg)` is never `msg.println()`.

```ts
const n = "hello".len()        // the string's own member answers the char count
```

Signatures may default parameters, literals only, the omitted argument staged at the call site whatever the callee class. Call sites may name arguments after positional ones: an enum case constructor fills its payload fields by name, while the function-call spellings parse the form and refuse at lowering. A last-argument lambda may be written after the call as a brace block, so `twice { k + 11 }` stages like `twice(() => k + 11)`.

```ts
fn connect(host: string, port: int = 8080) -> string { "${host}:${port}" }
const c = connect("db.local", 8081)
const d = connect("db.local")     // the omitted default stages at the call site

fn twice(f: fn() -> int) -> int { f() + f() }
const k = 10
const t = twice { k + 11 }        // trailing block: the written trailing lambda, staged the same
```

A block-local `fn` is an ordinary declaration: it recurses through its own name, its siblings call it, and a trailing block stages on it like on any callee.

```ts
fn run() -> int {
  fn step(n: int) -> int {
    if n < 1 { 0 } else { step(n - 1) + 1 }
  }
  fn twice(f: fn() -> int) -> int { f() + f() }
  twice { step(3) }
}
println("${run()}")
```

## Control flow

Every block opens with a visible token; statements are newline-terminated with no semicolons; trailing commas are allowed everywhere; `if` and `match` are expressions.

```ts
const a = 3
const b = 9
const m = if a >= b { a } else { b }
```

`match` is Rust-shaped: arms `pat => expr` separated by commas or newlines, guards `pat if cond`, or-patterns `a | b`, destructuring bindings, and `_`. A struct pattern tests its literal fields in place and binds the rest (`point { x: 1, y }`), an enum case arm tests and binds its payload the same way, and a failed test or guard slides to the next arm, so a can-fail arm needs a settling arm or a catchall. Exhaustiveness is checked by tag identity over the set algebra ("missing: timeout | refused"); a tuple scrutinee carrying a union element refuses at lowering.

```ts refuses
enum parse_error { bad_number(string), missing_field(string) }

fn parse_age(s: string) -> int | parse_error {
  match s.trim().parse_int() {
    parse_err => bad_number(s),
    n         => n,
  }
}

type fetch_err = net_err::timeout | net_err::refused | parse_error
fn retryable(e: fetch_err) -> bool {
  match e {
    timeout | refused => true,    // or-pattern over the transient members
    _                 => false,
  }
}

fn report(total: int, failed: int) -> string {
  match (total, failed) {
    (_, f) if f > 0 => "warning: ${f} row(s) failed",   // guard over a tuple pattern
    (0, _)          => "no valid users",
    (t, _)          => "total: ${t}",
  }
}
```

Loops are `for x in xs`, ranges `a..b` (exclusive) and `a..=b` (inclusive), and `while cond`, with `break` and `continue`. `in` takes a bare range on its right (`x in a..b`); list membership is the member call `xs.contains(x)`, and any other collection refuses (map membership reads through the checked `get` and `m.contains(k)`). A `for` over a list freezes the element count at loop entry, and a `for` over a string yields one `char` per code point over the stored UTF-8 bytes.

```ts
fn drill() {
  for i in 0..10 { println("${i}") }
  var n = 0
  while n < 3 { n = n + 1 }
}

drill()
```

The early-exit spelling is `if x is none { return missing }`, with refinement applying after it. `return` is a statement, never an arm's answer: a value-consumed position (an `if`/`match` arm used as an expression, a bare block initializer, an argument slot) refuses it (DS2039).

Precedence is one frozen C-family table, never extended, with no user-defined operators: postfix calls and subscripts, unary `!` `-`, `*` `/` `%`, `+` `-`, shifts, `&` `^` `|`, comparisons and `in`, `&&`, `||`, tightest first, so `x in a..b && flag` reads `(x in a..b) && flag`. The word-form operators are exactly `in` and `is`.

## Errors and extraction

Expected failures are union members of return types: storable data, one predicted branch in the VM, no exception machinery. `?` propagates, returning early on members outside the ok-type with checked containment (the enclosing return union must contain the propagated member).

```ts
enum parse_error { bad_number(string), missing_field(string) }

struct config { host: string, port: int?, retries: int }   // the extraction example's own record

fn parse_config(text: string) -> config | parse_error { config { host: text, port: none, retries: 3 } }
fn load_config(path: string) -> config | io_err | parse_error {
  const text = read_file(path)?          // non-members of config return early
  parse_config(text)?
}

const written = write_file("app.cfg", "localhost")   // () | io_err
if written is io_err { eprintln("app.cfg stayed unwritten") }
```

Every path-face spelling answers the union: `read_file(path)` `string | io_err`, `write_file(path, text)` `() | io_err`, `fs_list(dir)` `list[string] | io_err`, `file_size(path)` `int | io_err`, and `file_exists(path)` `bool | io_err` (an absent path answering false, a stat failure its class); the path round beside them — `mkdir(path)` one directory a single level deep with `already_exists` the branchable outcome, `remove(path)` one entry whatever it is (a directory only once empty, the non-empty directory answering the `io_other` floor), and `fs_size(path)` the entry's byte count — answers the same union, so library packages reach every one of them. A failed leg is a class member: `?`, `.err`/`.ok`, `is`, and `match` extract it and nothing halts. The handle constructors answer the same union (`open_file(path)` `file_handle | io_err`, `net_connect`, `net_listen`, `accept`, `accept_tls`, and the piped `proc_spawn` below): the handle word rides the success member, so a failed construction is a value the caller handles instead of a run that ends.

`.err(h)` and `.ok(h)` are set-difference-typed handlers: the result type is the incoming union minus what the handler covers. An un-annotated handler parameter takes the handled members' type, so a handler that uses its parameter at the handled type needs no annotation and an identity handler may drop it.

```ts
enum parse_error { bad_number(string), missing_field(string) }

struct config { host: string, port: int?, retries: int }   // the extraction example's own record

fn parse_config(text: string) -> config | parse_error { config { host: text, port: none, retries: 3 } }
fn load_config(path: string) -> config | io_err | parse_error {
  const text = read_file(path)?
  parse_config(text)?
}

const cfg = load_config("app.cfg").err((e) => config { host: "localhost", port: none, retries: 3 })
// result type: (config | io_err | parse_error) - (io_err | parse_error) == config
const port = cfg.port.unwrap_or(8080)                       // int? -> int, eager fallback
const p2 = cfg.port.unwrap_or_else(() => 8081)              // lazy variant
fn require_name(m: map[string, string]) -> string | parse_error {
  m.get("name").ok_or(missing_field("name"))?               // early exit with a new value
}
println("${cfg.host} ${port} ${p2} ${require_name(map[string, string]()).err((e) => "?")}")
```

The @std extraction family (`unwrap_or`, `unwrap_or_else`, `ok_or`, `map_err`) plus `.err`/`.ok` are UFCS-callable generic functions with fully local typing. Bugs panic unhandleably: the fiber aborts, linear deinits run during the frame walk, and the trap surfaces at the nursery or supervisor boundary. Deliberate abort is `panic(msg)`, an ambient declaration over the builtin trap primitive that every source sharing @std reaches, library packages included — the @std assert family composes over it (`assert(cond, msg)` the bool gate; the equality pair spells one concrete member per scalar width, `assert_eq_int`/`assert_eq_float`/`assert_eq_string`/`assert_eq_bool`, the message rendering over a type variable the concrete members' seam while the generic abort arm typechecks over `never`), while `die(msg)` stays a host provision the `ds` CLI installs for `run`/`dev`/`repl` and withholds from tests, embedders, and `--no-ambient`. The process face rides the `proc` capability of `platform "std"`: `args()` answers the process arguments `ds run --args` stages, `env(name)` reads one variable into the checked none member, `read_line()` answers stdin's next line, `eprint`/`eprintln` write stderr, `proc_run(cmd, args)` answers a spawned child's exit status, and piped `proc_spawn(cmd, args)` answers `proc_handle | io_err`, the handle linear — `write` feeds the child's stdin, `read_out`/`read_err` take the captured output and diagnostics (the empty string a pipe's orderly end), `close_in` is the idempotent end-of-input while the handle stays live, `wait` answers the exit status idempotently, `try_wait` the non-blocking `int | none` poll, and the closing deinit kills and reaps a still-running child. `exit(code)` ends the process with a deliberate status through the proc capability's own op row, so a host refusing the capability refuses the spelling at install; the installing CLI owns what the code means: 0 clean, 1 trapped; a negative code traps — the run answers 1 with the standard trap note, a deliberate failure never reading as clean success — and a code above 255 wraps to its low byte, POSIX process semantics. The entry's answer is the program's verdict, keyed on the entry's declared return type: a declared `()` answer exits 0 silent; a declared `int` answer is the exit code itself — a value outside 0..=255 clamps to 255, and `--print-result` still prints the value, the print and the verdict orthogonal — and a member of the standard failure family (`io_err`, `net_err`, `parse_err`, `utf8_err`, plus the error box's `box_err`) landing on the boundary renders the same failure line the folded script entry prints plus the armed error trace and exits 1, an exit the outside world cannot tell from a trap — and a script whose last top-level statement hands back a pure failure union with no `?` (a bare `cleanup()` answering `io_err`) halts through that same boundary, so a bare failure tail never reads as a silent success; every other declared answer is data, printing under `--print-result` and exiting 0, so a bool, record, or custom-union answer never becomes a status or an error. The never-returning calls — `exit`, `die`, `panic`, and the ambient's private `trap` — declare `-> never`, so the call sits in any value position: a block tail against an annotated return, a match arm (its answer stays out of the widened result), a handler body, and a script's folded main all take it, the deliberate status or the trap line the run's own answer. No value inhabits the type: a binding annotation, a parameter, a field, or a case payload typed `never` refuses (DS2053), and a generic return variable no parameter mentions — the retired wildcard spelling — refuses at the declaration (DS2054).

The application boundary's catch-all is the ambient error box: `box_err` is one tag carrying any member of the failure taxonomy (`any_err` is exactly `io_err | net_err | parse_err | utf8_err | race_err`) beside the boundary's own message. The conversion is never implicit — `box_err.of(e, msg)` inside a `map_err` handler — and `?` then carries the box out like any other member, so a box site's return union names `box_err` and an un-converted failure still refuses the containment check; the payload extracts whole through `b.payload` and the member arms.

```ts
fn parse_port(text: string) -> int | box_err {
  text.trim().parse_int().map_err((e: parse_err) => box_err.of(e, "port is not a number"))?
}

const port = parse_port("eighty")
if port is box_err {
  match port.payload {
    parse_err { pos } => println("${port.msg} at ${pos}"),
    _ => println(port.msg),
  }
} else {
  println("port ${port}")
}
```

The library-boundary idiom: a package exports one alias as its whole error surface (`pub type http_err = io_err::timed_out | net_err::refused | net_err::net_other` over the taxonomy's enum members, the qualified case spelling carrying the per-function precision), and callers write their own wider unions around it — `?`'s checked containment absorbs the alias's growth, so the library adding a member never edits its callers, and an exhaustive `match` over the alias is the only caller surface a new member breaks (the same blast radius an enum variant carries anywhere).

## Linearity

Every value is affine: moving it into a new binding, a consume-mode call, or a return kills the old binding, and use-after-move is a compile error rendered as a two-span linear diagnostic. Checking is one intraprocedural forward pass over last uses, with no lifetime annotations and no mode syntax at call sites.

`~Copyable` is a negated set constraint marking real resources (file descriptors, locks, foreign memory): such values cannot be copied or lost, `deinit` running exactly once at the unique instance's death, on every path including early return, panic, and cancellation teardown. The ambient's resources carry the pattern: `open_file` answers `file_handle | io_err`, `net_connect` answers `net_handle | net_err` served by `send`/`recv`/`close_conn` (fallible reads answering `() | net_err` and `string | net_err`), and `net_listen` answers `net_listener | net_err` served by `accept` (answering `net_handle | net_err`), `close_listener`, and `local_addr` (the bound `host:port`, a port-0 bind's report). The handle is a union member and its claim rides the union: a value whose tag names the handle member runs the member's deinit, a class member runs none, and the body binds the handle behind `is` or a member arm (`match l { ... l => l, }`) before using it. A deinit closes what an explicit close already closed. Phantom-state unions (`file[open] | file[closed]`) typestate on the same marker; explicit `drop` is a debug and FFI tool.

`box[t]` is the one explicit owning pointer: `box[t](x)` moves one value into one heap object, `b.get()` borrows it (no count, its reach ending with the statement), `b.set(x)` replaces it in place, and `b.unbox()` moves it out whole-span at the last share. A recursive declaration spells its recursion through a container word (`box[t]`, `list[t]`), a field nesting back into its own declaration with none refusing (DS2059). A deinit-carrying held value rides the container as one hook fact fired at exactly one door: the container's death, the store's replaced value, or the take's answer, whose own claim owns the hook from there.

A union may carry one deinit-carrying member (`lease | expired`). The value stays affine, so the handle has exactly one owner, and the lowering reserves that member's payload span so the tag word is the hook's guard: a death reads the tag, fires the member's `deinit` only on the arm holding it, and the error arm carries no claim, releasing its fields like any data. The consumer surface is the ordinary one — `?` hands the handle out on the arm the return union keeps, `.ok(f)` and `.err(f)` carry the one claim onto their answer, and a `match` arm narrowing to the member keeps it. The single claim word buys two costs: the reservation can widen an existing union's region so no other member's field shares the handle's words, and every death of such a value spends one tag test.

```ts
struct lease: ~Copyable {
  slot: int
  deinit { println("release ${self.slot}") }
}
tag expired

fn acquire(slot: int) -> lease { lease { slot } }
fn renew(l: lease) -> lease | expired { acquire(l.slot + 1) }
fn renew_twice(l: lease) -> lease | expired { renew(l)? }

fn describe(move l: lease | expired) -> string {
  l.ok((h: lease) => "held ${h.slot}").err((_) => "expired")
}

println(describe(acquire(1)))                // the handler's arm lets the handle die there
println(describe(renew_twice(acquire(7))))   // the kept arm carries the new handle out
println(describe(expired))                   // the error arm fires no hook
```

```ts
struct freed: ~Copyable {
  id: int
  deinit { println("free ${self.id}") }
}
struct node { v: int, next: box[node] | none }

fn release() {
  const b = box[freed](freed { id: 0 })
  println("made")            // the container's death fires the held claim
}

const chain = box[node](node { v: 1, next: box[node](node { v: 2, next: none }) })
println("chain ${chain.get().v} ${chain.get().next.ok((b: box[node]) => b.get().v).err((_) => 0)}")
release()
const held = box[freed](freed { id: 1 })
println("read ${held.get().id}")            // the read borrows: no hook
held.set(freed { id: 2 })                 // the store's replaced value fires
const out = held.unbox()                  // the take's answer owns the claim and fires at its death
println("took ${out.id}")
```

```ts refuses
struct node { v: int, next: node }   // the recursion must spell through a container word
```

Mutation has one channel, a named call on an owned receiver with a `mut` mode, lexically visible at the call. Parameter modes are fixed at the definition site: default borrow (immutable), `mut` (an exclusive re-storable window, where the callee may re-seat its parameter and the caller never observes it), and `move` (a consuming hand-off, the deinit claim riding the move). Call sites carry zero mode syntax; inside a window are zero runtime checks, alias-freeness being proven, and outside it everything is shared-immutable.

```ts
type raw_fd = int
struct file: ~Copyable {
  fd: raw_fd
  deinit { println("closing ${self.fd}") }     // exactly once, on every path
}

fn size(s: string) -> int { s.len() }          // borrow: immutable for the call
fn read_all(f: mut file) -> string { "" }      // exclusive mutable window
fn close(move h: file) -> int { h.fd }         // consume: dies and deinits here

println("${size("x")} ${close(file { fd: 3 })}")
```

Assignment into a place is sugar over that one channel: `p.x = v`, a nested field path, `xs[i] = v`, `m[k] = v`, and nestings such as `xs[i].x.y = v` and `rows[i][j] = v` (the element reads back and stores through the same window). The root is a `var` binding or a `mut` parameter (a `const` root is a compile error), each index or key evaluates once, and a compound operator (`xs[i] += 1`, `rows[i][j] <<= n`, `p.name += "!"`) reads the place and writes the result through the same path. The place must resolve: an out-of-range index traps like the store, and an absent map key halts at the read, where only the plain `m[k] = v` inserts.

## Collections and iteration

Collections are linear-mutable copy-on-write: mutating calls take an exclusive window over the receiver and reuse it in place if and only if it is uniquely owned. Exclusivity is by spelling: a mutating call's receiver is a `var` binding or a fresh value, and a `const` receiver is a compile error. Functional updates (`map`, `filter`, `reduce` and friends) copy only when their source is aliased, a perf note and never an error; persistent structures are ordinary library types, `bytes` the unboxed immutable byte string. A record element is one unit: the checked `get` answers `t | none` whole, fields project out, and the copy closes move whole spans.

```ts
struct user { name: string, age: int }

var club = list[user]()
club.push(user { name: "ada", age: 45 })                       // the whole span lands in place
club.push(user { name: "bob", age: 15 })
const cell = club.get(0)                                      // user | none, the checked read
const who = cell.ok((u: user) => u.name).err((_) => "?")  // fields project out
const grown = club.tail().cons(user { name: "eve", age: 30 })   // cons and tail move whole spans
const roster = grown.collect()                                 // the whole-list copy
for u in roster { println("user ${u.name}") }
```

`cons` and `tail` are closes, not views: each call answers a fresh list and copies the whole element span, O(n) words per call, so a cons build or a tail drain over a long list is quadratic by design — build forward with `push` into a `var` list and walk with a `for` when the shape allows, keeping `cons`/`tail` for small lists and whole-span demonstrations.

The mutation and membership members share the same exclusive window: `xs.insert(i, x)` splices, `xs.remove(i)` and `m.remove(k)` delete one element or row (a missing map key a no-op), `xs.clear()` empties, `xs.contains(x)` and `m.contains(k)` read membership, and `m.entries()` answers the entry-order `list[(k, v)]`; assignment sugar writes places in place over a `var` root — `p.x = v`, `xs[i] = v`, and nestings of both (`xs[i].x.y = v`) — with an out-of-range store trapping rather than answering a miss, a `const` receiver refusing (DS3006), and a compound operator over a place chain keeping the plain-binding refusal this round (DS2002).

Iteration is combinators plus `for`, over one hidden linear cursor that linearity lets the compiler strip bounds checks from; chains fuse into loops. Subscripts are single-element (`xs[0]`) with no slicing sugar. String slices are library calls on the string's member tier: checked `s.substring(0, 2)` answers `string | none` on char boundaries, `s.char_at(i)` answers `char | none` as the explicit positional access while `for c in s` is the blessed walk, `s.split(sep)` takes one `char` or string separator, and the list's `xs.join(sep)` member renders it around the same pair. The additive face stays on the same scalar coordinate: `s.starts_with(prefix)`/`s.ends_with(suffix)` answer the byte-prefix facts, `s.byte_len()` the O(1) stored byte count beside `s.len()`'s scalar count, and `c.utf8_len()` the scalar's 1..4-byte UTF-8 width; grapheme segmentation and display width stay @std territory. The format face sits on the scalar member tiers: `n.hex()` renders an int's lowercase hex digits (a negative word keeps its sign), and `s.pad_left(width, pad)`/`s.pad_right(width, pad)` align a string to a width with a `char` pad, a longer string answering itself; a retired free spelling of these names refuses naming its member form (DS4017). `xs.len()` and `m.len()` answer through the collection members' own type tiers.

```ts
println(255.hex())                     // ff: the int's lowercase hex digits
println((-9).hex())                    // -9: a negative word keeps its sign
println("7".pad_left(3, '0'))          // 007: the pad char fills to the width
println("7".pad_right(3, '.'))

const csv = "a,b,c"
const head = csv.view(0, 1)
println(head.ok((v: string_view) => v.text()).err((_) => "?"))   // a: the view materialized
const cell = csv.view(2, 5)
if cell is none {
  println("no view")
} else {
  println("len ${cell.len()} char ${cell.char_at(0).ok((x: char) => x).err((_) => '?')}")
}
println(csv.split(',').join("|"))      // the list's separator member
```

```ts
struct user { name: string, age: int }
enum parse_error { bad_number(string), missing_field(string) }

fn parse_user(row: map[string, string]) -> user | parse_error {
  const name = row.get("name").ok_or(missing_field("name"))?
  const age_text = row.get("age").ok_or(missing_field("age"))?
  const age = age_text.parse_int().map_err((_) => bad_number(age_text))?   // the ambient parse_err member remaps into the file's own error
  user { name, age }
}

var ada = map[string, string]()
ada["name"] = "ada"
ada["age"] = "45"
const rows = [ada]                       // rows: the decoded csv rows
var users = list[user]()
var errors = list[parse_error]()
for r in rows.map(parse_user) {
  if r is parse_error { errors.push(r) } else { users.push(r) }
}
const total = users.filter((u) => u.age >= 18).map((u) => u.age * 2).reduce(0, (a, b) => a + b)
```

`list[record]` and `list[(int, string)]` carry whole word spans across each read, close (`cons`, `tail`, `collect`, `xs.concat(ys)`), and combinator; a union element rides its whole span through each of those, with `cons` over a union-element list and content `==` refusing at lowering, and a tuple arm resolves no member. `bytes` is one immutable byte string per value: `bytes_of`/`byte_list` bridge to `list[byte]`, `len`, the checked `byte_at` (`byte | none`), payload `==`, `show` as a byte list, lexicographic `ord`/`hash`, and the `utf8_encode`/`utf8_decode` bridges. The collections carry `show` themselves: a list renders `[e0, e1, ...]` in element order, a map `{k0: v0, k1: v1, ...}` in entry order, tuples `(a, b)`, and `none` the absence sentinel — each part through its own `show`, so strings spell the quoted form and floats the dotted one, nesting composing into one single-line text; `str(xs)` and the interpolation answer the same face over a container (no raw container face exists), and a container whose element type carries no `show` refuses until one exists. A derived show renders a struct's fields and an enum's payloads in declaration order, and a part without an instance refuses at that part's own span.
Zero-copy reads are library types, not language: the @std `arena[t]` owns its elements in place and hands out copyable one-word handles — the arena a shared object, so `a.insert(x)`, `a.remove(h)`, and `a.at(h)` take plain receivers and every copy of the word aliases the one slot table (`var b = a; a.insert(x)` is visible at `b.len()`), `a.len()`, a dangling handle a deterministic trap at `at`/`remove` — the id-plus-table shape that owns cyclic graphs owned structures cannot spell; under the collection value semantics `a.at(h)` answers the element as one counted share, so a mutating native on the shared-count answer copies (the stored element unchanged), while the cyclic-graph construction pattern builds through `a.ref(h)` and walks through `deref` (a `ref[t]` fits the arena slot's whole-span element since 2026-11-28, item 178; the graph face below); and `string_view` reads a slice without `substring` allocation (`s.view(start, end)` the bounds-checked construction answering `string_view | none`, then the view's own tier: `v.len()`, the checked `v.char_at(i)`, the composing `v.slice(start, end)`, `v.eq(other)`, and `v.text()` the one materializing door).

The read side of aliasing is a language type: `a.ref(h)` mints a checked `ref[t]` to the element behind a live handle, remembering the arena object and the slot instead of copying the element, and `r.deref()` reads it back under an O(1) check — a removed slot or a replaced arena traps deterministically (`StaleReference`, `UnknownObject`) instead of ever reading a stale slot. The grant is read-only, same-fiber, and arena-scoped: a reference lives in a field, a tuple element, a collection element, a map value, a union member, or a same-fiber closure capture, and refuses in three classes — a write through the deref place (DS2056: an assignment, a `mut`-receiving call, a consuming store; no write member exists), every cross-fiber seam (DS2057: a spawn capture, a channel payload, a fork-join answer, a nursery failure payload), and a surface that cannot carry it (DS2058: a linked package's field, parameter, or return). The deref's answer is borrowed: it moves no count, and its reach is the enclosing statement, ending at the first `mut` window over the arena.

```ts
struct cursor { r: ref[int], label: string }

var a = arena[int]()
const h = a.insert(41)
const node = cursor { r: a.ref(h), label: "first" }   // a field holds the reference
println("read ${node.r.deref()} ${node.label}")
const copy = node.r
println("copy ${copy.deref()} same ${copy == node.r}")
a.remove(h)
const fresh = a.insert(7)
println("fresh slot lands elsewhere ${fresh != h} len ${a.len()}")
```

## Traits and generics

A trait is a set-theoretic interface; an instance is declared for a type head; receivers are `self` (borrow) or `mut self` (exclusive window), typed `Self`.

```ts
trait renderable {
  fn render(self) -> string
}
impl renderable for int {
  fn render(self) -> string { str(self) }
}
impl[t: renderable] renderable for list[t] {
  fn render(self) -> string { "[" + self.map((x) => x.render()).join(',') + "]" }
}

println([1, 2, 3].render())
```

A trait member's default lives in the trait declaration: impls omit it and both call spellings stage the declared literal, while an inherent impl member keeps its own.

```ts
trait sized {
  fn pad(self, by: int = 1) -> int            // the declaration owns the default
}
impl sized for int {
  fn pad(self, by: int) -> int { self + by }  // impls omit it
}
struct counter { ticks: int }
impl counter {
  fn bump(self, by: int = 3) -> int { self.ticks + by }  // an inherent member keeps its own
}
const a = 3.pad()                      // 4: the declared literal stages when omitted
const b = sized::pad(3, 10)            // 13: a written argument, either spelling
const c = counter { ticks: 1 }.bump()  // 4
```

An impl member may omit the receiver: `impl gauge { fn make(level: int) -> gauge }` is called through its type name (`gauge.make(4)`) or an instantiated application (`list[int].make()`, the applied type solving as the call's `Self` and binding a generic impl's head variables, while a bare type name cannot reach a generic impl's members). Such a member is type-keyed and static, and the `default` derive answers through the same surface (`point.default()`); trait members keep the receiver.

Coherence is pairwise disjointness of one trait's instance heads — every pair proves `H1 & H2 = empty` — checked at each declaration, over the package's closed instance set, and at link time; generic heads count through their instantiations, so `impl shows for list[int]` and `impl [t: shows] shows for list[t]` overlap at `list[int]`. Any module may implement for any type, foreign included: no orphan rule, no newtype, no priority machinery. An overlap error names both heads and a witness value type, union heads decompose per branch, and a `& ~trait` bound carves exclusivity where overlap is intended.

An impl may carry a name — `impl renderable for report as compact` — and the name moves it out of the default vocabulary: plain spellings keep answering the unnamed impls exactly as before, and the named instance answers only a call site that selects it, `r.render() as compact` (the qualified spelling selects the same instance, `renderable::render(r) as compact`). Two impls of one trait over one head coexist when their names differ — the escape for two legitimate behaviors one head wants — while the same name twice keeps the overlap refusal; a bound, a nested proof demand, or a generic body's runtime evidence never sees a named instance, and a selection naming no serving impl refuses naming the vocabulary. A selection on a call that dispatches no trait instance refuses too.

Generics carry one clause — `[t: c]` on functions, `[t]` on types — and a generic body instantiates per entering word shape: call sites pass evidence words (statically resolved instances or runtime slots behind inline caches), and the JIT may specialize lazily. Dispatch comes from types and the set algebra, never declaration order or priority; no HKT, no GATs.

```ts refuses
struct stack[t] { items: list[t] }
fn push[t: ~Copyable](s: stack[t], x: t) -> stack[t] { stack { items: s.items.cons(x) } }
```

Trait dispatch, generic impls, and transitively chained nested dispatch are legal; a generic body entered through a variable-naming site keeps the one-word runtime-evidence seam, so a multi-word substitution there refuses at the entering site. A user-declared generic struct or enum's application constructs, reads, and narrows like the nominal head: a multi-case application's value is the union over its cases, so a wider union's arm dispatches the application's tag before the case's, while a single-case application lays out as its sole case's shape with no tag word; `is` narrows either application out of a wider union, the binder re-based at the application's region. A position holding several applications of one head spells the application beside the case: the constructor as `slot::filled[int](7)` (the bracket argument on the case path, which carries no type-argument segment of its own) and a match arm as `slot::filled(v): slot[int]`, the arm annotation naming the application the case fills. A generic fn used as a value, a generic lambda value, and a builtin generic native (`cons`, `first`) over a bare variable refuse at lowering.

```ts
enum opt[t] { some(t), nada }
enum only_one[t] { only(t) }
tag note

fn total(u: opt[int] | note) -> int {
  match u {
    some(n) => n,
    nada => 0,
    note => -1,
  }
}

fn unwrap(u: only_one[int] | note) -> int {
  if u is only_one[int] { match u { only(n) => n } } else { -1 }
}

fn narrowed(u: opt[int] | note) -> int {
  if u is opt[int] { match u { some(n) => n, nada => 0 } } else { -1 }
}

println("${total(some(7))} ${total(nada)} ${total(note)} ${unwrap(only(3))} ${unwrap(note)} ${narrowed(some(4))} ${narrowed(nada)} ${narrowed(note)}")
```

Operators are fixed traits — `+` to `add`, indexing to `index` — over a closed token set under the frozen precedence table, `==` never overloadable, and the operator traits are surface only (user `+` refuses at the checker). Derives cover the mechanical cases (`hash`, `show`, `ord` as field-order lexicographic, `clone`, `default`, and the serialization pair `to_<driver>`/`from_<driver>` — `to_json`/`from_json` the first driver's spelling, any package's document type binding the shared codec face routing through the same synthesis), and `==` never derives. An enum's `default()` answers its first case, or the one `#[default]` annotates, which also settles a defaulting struct field typing the union; an un-annotated union-typed field refuses as ambiguous, and an annotated member whose payload spells the union again refuses as a cycle. A generic struct admits at the attribute — the trait families' parts dispatch through the added bound — and refuses at the doors: lowering owns the member's receiver frame, `default`'s construction, and `from_json`'s answer (a concrete application of a user generic struct has no runtime value), while a variable part of the type-keyed families (`default` and the json pair, their members never bound) refuses at the attribute. A unit-only generic enum derives `show`/`ord`/`hash`/`to_json`, the arms resolving their unit-case atoms over every application of the head, while a payloaded case over the generic head and a generic enum under the constructing families `clone`/`default`/`from_json` keep the attribute refusal (a constructed case types as its own atom, never the applied head). A zero-case enum hosts every family over the empty head but `default` (an empty enum has no value): the trait families vacuously, the json walks with `from_json` answering `parse_err` unconditionally and `to_json` vacuous.

Comptime is the language itself: a free fn whose parameters are all `comptime` (`comptime t: type` over the builtin `type` atom, or a scalar annotation taking a plain literal) evaluates its calls at compile time on the same VM in a world-fenced context, and may call an ordinary helper whose solved effect row is pure or trap alone. The answer, a scalar or a list, embeds at the call site as the literal a user would have written. No macros of any level exist, so hygiene is deleted structurally. Reflection is comptime-only: `fields(t)` walks a struct's fields or an enum's cases as (name, type, tag) records (a case's `type` its payload atom, `none` when it constructs bare, its `tag` its constructor name), `type_name` spells a type, and runtime type questions use the tags the data carries. A record's `type` member is a check-time fact: `f.type` names the field's own type, feeding a `type_name` call or a nested `fields(f.type)` loop that unrolls one copy per field of that struct type, with the nested record's `name`, `tag`, and `type` composing at any depth.

```ts
struct addr { street: string, zip: int }
struct person { home: addr, work: addr }

fn schema(comptime t: type) -> string {
  var s = ""
  for f in fields(t) {
    for g in fields(f.type) { s += f.name + "." + g.name + ":" + type_name(g.type) + " " }
  }
  s
}

println(schema(person))   // home.street:string home.zip:int work.street:string work.zip:int
```

```ts
#[derive(hash, show, ord)]
struct point { x: int, y: int }

println(point { x: 1, y: 2 }.show())
```

```ts
struct page { title: string, views: int }
enum tone { quiet, loud { volume: int } }

fn schema(comptime t: type) -> string {
  var s = "{"
  for f in fields(t) { s += f.name + ": " + type_name(f.type) + ", " }
  s + "}"
}

fn cases(comptime t: type) -> string {
  var s = "{"
  for c in fields(t) { s += c.name + ": " + type_name(c.type) + "/" + c.tag + ", " }
  s + "}"
}

println(schema(page))  // {title: string, views: int, }: a constant before anything runs
println(cases(tone))   // {quiet: none/quiet, loud: loud/loud, }: payload atom or none, tag the constructor
```

JSON is the ambient's `json` face: the predeclared enum's cases cover the grammar's shapes (`json_string { string }`, `json_object { map[string, json] }` among them), `parse_json: (string) -> json | parse_err` reads one document, `to_json: (json) -> string` writes the minified form back, and the typed readers walk a still-open shape (`json_member` answers `json | none`, each `json_as_*` reader its scalar or `parse_err`). `byte` (0-255) and `u32` ride json numbers, `char` a one-character string, `bytes` an array of one element per payload byte, an out-of-range or wrong-shaped value answering `parse_err`. Derive closes a declared shape: `from_json(v: json) -> Self | parse_err` reads one member per field — a missing required member answering `parse_err`, an optional field reading absence as `none`, a list field walking the array (a `t?` element reading each present element, a json `null` refusing like any wrong shape), a deriving field composing — and `to_json(v: Self) -> json` mirrors it, an absent optional leaving its member out (an optional nested inside a part included, a `t?` list element skipping its absent elements, an optional payload field leaving its member out). An enum target reads its unit cases from their names, its sole payloaded case from the payload's bare shape (an object for a struct payload, an array for a tuple), and several payloaded cases from the one-member object each case's own name keys. The shared refusal classes stay: a tag, a tuple field, and `~Copyable` parts.

```ts
#[derive(from_json, to_json)]
struct user { name: string, age: int, email: string? }

fn roundtrip(text: string) -> string {
  const j = parse_json(text)
  if j is parse_err {
    "not a document"
  } else {
    const u = user.from_json(j)
    if u is parse_err { "not a user" } else { user.to_json(u).to_json() }
  }
}

println(roundtrip("{\"name\": \"ada\", \"age\": 45}"))
// {"name":"ada","age":45}: the absent optional stays absent, the write minified
```

## Modules and script mode

Definitions (the identity and visibility unit) live in files (a namespace spelling); files in one package share one namespace — no intra-package imports, intra-package cycles legal — and the package is the compilation unit; the module is the `ds.pkg` manifest, whose hash cascade makes it the lock. Cross-package cycles are a link error.

Module bodies are pure compile-time declarations; in script mode only, the entry file's top-level statements compile into a synthesized `main`, and imported files stay pure.

A package's `tests/` directory holds its tests: every `.ds` file below it, at any depth, is an independent script entry composed beside the package's own members and named by its path relative to `tests/`, `ds test .` runs them all in ascending name order, and a test passes when its run exits clean — a trap or a deliberate nonzero `exit` fails it with its output shown. `ds test . --filter <substring>` runs only the discovered names holding the substring, `ds test . --list` prints the run set without running, and a filter matching none of them refuses. A package root without `tests/` answers `no tests`, while a `tests/` entry that can never be a test — a non-`.ds` file (a compiled `.dsmod` included) or an empty directory — refuses instead of being skipped.

A line-initial `##` at top level separates blocks (the rest of the line is free text); definitions are order-independent, and a file without separators is one block. `///` is a doc comment attaching to the next definition, member or field included; `//` is the ordinary comment.

```ts refuses
## state

tag disk_full

## io helpers

/// reads the whole text
fn read_all(f: string) -> string { f.to_upper() }
```

Visibility is private by default; `pub(pkg)` opens package-wide (tests included) and never enters the interface; `pub` opens to dependents and enters the generated `.dsi`, the reviewable API surface `ds info` writes.

Imports are symbol-selective, aliasable, and conditional per target, unified on the sigil form, and a `pub import` row is a re-export:

```ts refuses
import @std/csv (reader)
import acme/pipeline/schema (entry, parse_row)
import acme/pipeline/io as pio
import acme/pipeline/fs if os == "windows"
pub import @deep (base, base as origin, step, unit)
```

A pub row's bound selections join the package's export surface under the names the row bound (alias included), a dependent binding them like the package's own exports, while a private row's binding stays internal. A condition names the `os` or `arch` key against one lowercase target-triple word and evaluates against the compiler's own target when the import is read: a false condition leaves the import out on that target (no link, no bindings), a condition outside the vocabulary refuses (DS4024). Refusals: a selectionless `pub import` re-exports nothing, `pub(pkg)` names nothing on an import, and `pub import @std` refuses — the merged ambient binds the compile's own names, never import-bound ones.

Script mode is zero-config: `ds run script.ds` compiles and runs the entry file, and a `ds.pkg` beside it makes the run a package run over the content-addressed store (`$DS_CACHE/pkg`). The run and checked-prefix tiers under `$DS_CACHE/ir` and `$DS_CACHE/dsi` keep 512 MiB by default and evict their oldest entries on write; `$DS_CACHE_LIMIT` overrides the budget (a byte count, or `<n>M`/`<n>G`). `$DS_REGISTRY` names a registry, a local index root or a git remote URL (`https://...`, `file://...`), whose verified fetch fills the store's misses; `ds save <pkg-root>` installs a working-tree package into the store.

```ts refuses
import @std/csv

fn greet(row: entry) -> string {
  match row.get("name") {
    none => "hello, stranger",
    nm   => "hello, ${nm}",
  }
}

const rows = reader("users.csv").err((e) => [])
for row in rows {
  println(greet(row))
}
```

`ds run` folds an entry file's top-level statements into a synthesized `main`; `ds build` records the declared imports into the link table; an `@std` import's selections validate against the exported surface. A linked import binds callables, plain-literal consts, flat struct types over the link vocabulary (the ambient scalar and `bytes` words, the list/map/optional containers and positional tuples over it, and the member's own linked or re-exported types, a partial case-subset union field included), non-generic enums and aliases (a body over the same vocabulary, an alias chain, and a union body among them), and bodiless structs, seeding the consumer's tag table; a computed or mutable const, a deeper foreign type, a trait member, an impl body, and a generic or defaulted function refuse as the unbindable shape (DS4021). `@std` is itself a package split between the shrunk core and the members moved into its own ds source (the json face and the bodied PRNG and fork-join seams; the demo face that first migrated there retired 2026-12-02); the collection member tier, the string face, the format family, the zero-copy view, the race triple, and the ordering pair are the core's own member tiers: a package compile whose graph declares the dep registers the shrunk core and binds the linked face through its `@std` imports, while every entry session — `ds run`, `ds check`, `ds dev`, the REPL, and the LSP — composes the merged ambient, the one reading where every migrated name resolves bare and `import @std (...)` binds the ambient's own defs (the extraction example's `config` being the example's own declaration now). `ds run`/`ds build` resolve the default bundle ahead of the compile either way; the csv row above refuses at the import itself in every front end, naming the member the bundle does not carry: an `@std/<module>` path's module segment names one of the reserved package's public modules (`io`, `json`, `codec`, `datetime`, `error`), and a segment naming none refuses (DS4019) ahead of its selections.

`ds repl` appends declarations as their own blocks and folds statements into a REPL-owned `main`, each submission printing the value, its inferred type, and its effect row. The frame parks between submissions and resumes at the new statement, so prior statements run once; a trapping line rolls back without committing, its deinit-carrying bindings firing once on the drain. `:drop <name>` fires one live binding's deinit, `:reset` clears the session, `:quit` leaves.

`ds dev file.ds --hot` injects the suspension itself: a loop-driving entry parks at its back edge every watch round, so no language spelling exists; every saved edit recompiles and swaps the module in place, the parked frame's next call running the new code. A `ds.pkg` beside the file turns the watch over the package root it names, and `--args` stages the entry's parameters as `ds run` does.

`ds lsp` answers, over stdio, the hovering position's checked type with its effect row, preceded by the declaration's `.dsi` signature line when the position names an exported one; a word an import selection names but the open documents alone leave unknown answers its line from the linked dependency's cached `.dsi` artifact, the resolution re-run mid-session when the package's consumed inputs change. Completion offers the visible names (ambient first, package next, local scopes innermost-first), a dot receiver's members and UFCS candidates, the in-scope type variables in a type position, fixed declaration skeletons behind a typed keyword prefix, and auto-import edits binding an unresolved prefix through the file's `@std` import row; definitions, references, rename, document symbols, whole-document and on-type formatting, and semantic tokens answer beside them; a rename edits the open documents' package alone, and a name a dependency package exports refuses, naming that package, since neither the declaring files nor the dependents referencing the name are loaded.

World-touching APIs (console, files, net, time) follow the capability idiom: the `ds` CLI installs an ambient platform handler for scripts behind the source's declaration (`std` the full face, `embed` console-only with every other world op refusing at install), so `println` above just runs, while tests and embedders pass the capability explicitly (`println(io, msg)`); there is no effect syntax. Foreign code enters as opaque linear C handles behind `extern fn` (double-free is a compile error); native libraries are package artifacts, the manifest pinning each under `[artifacts]` as `name = { ver, target, hash }` for one target triple, or as an `[artifacts.<name>]` block holding `ver` beside an `[artifacts.<name>.targets]` section of `triple = "hash"` rows when the library ships for several; a run selects each artifact's row for the host triple (assembled from the build's arch/os, the ABI segment defaulted `gnu` on linux and `msvc` on windows), `DS_TARGET` or `--target` on `ds run`/`ds build`/`ds test`/`ds bind` naming another triple, an artifact declaring no row for the selected triple refusing at install before any compile, `ds bind --all` reporting every declared variant, and `ds bind <entry-or-root>` resolving the graph as a run does and reporting each installed artifact's identity and exported C symbols. A musl-built `ds` folds to the `gnu` spelling (the cfg cannot tell the two apart) and must set `DS_TARGET`.

A bound extern calls the installed library: `extern "math" fn ds_add(left: int, right: int) -> int` names the `[artifacts]` entry between `extern` and `fn`, binding the declaration to the library owning the `ds_add` C symbol, so `ds_add(20, 22)` answers `42`. The serving slice takes `int`, `bool`, and `float` words, a `string` or `bytes` parameter riding a call-scoped (pointer, length) pair, a `string` or `bytes` return as the pair the callee answers (its bytes copied into the interpreter's heap before the foreign frame dies, so the callee keeps its buffer and a repeated answer may reuse it), a unit return riding the absent word, any C-word arity (a pair occupying two words): a signature within four C words dispatches over the enumerated transmute, a wider one over the libffi CIF path. Outside the slice the refusal names the boundary: linear handles, richer aggregates, a generic, a bound extern used as a callable value, and a symbol the artifact does not export all refuse at lowering. A declared artifact no source binds never loads, while a binding run loads it at start; a bound extern outside a package run refuses. The binding is panic=abort, and a blocking foreign call pins its fiber, so preemption and cancellation observe only after it returns.

## Concurrency

Concurrency is stackful VM fibers in mandatory nurseries: `spawn` exists only inside a `nursery` block, whose scope exit joins children, has the first failure cancel siblings, and unions child errors out at the boundary, a payloaded member riding its whole value out and extracting like any union value. The block's value is the children's answers collected in spawn order — one list element per `spawn`, each the spawned body's own answer — and a spawned body may not hold a `mut` window over a binding that outlives the block. Code is blocking-style with no colors and no `await`, tail calls stay guaranteed per fiber, and bare detach requires an explicit root nursery or supervisor.

```ts
type fetch_err = net_err::timeout | net_err::refused
fn fetch_body(url: string) -> string | fetch_err {
  if url == "https://down.ds" { net_err::refused } else { "body of ${url}" }
}
fn fetch_all(urls: list[string]) -> list[string] | fetch_err {
  nursery {
    for url in urls {
      spawn {
        match fetch_body(url) {
          timeout => cancel(net_err::timeout)
          refused => cancel(net_err::refused)
          body    => body,
        }
      }
    }
  }
}
const pages = fetch_all(["https://ds.dev", "https://down.ds"])
match pages {
  timeout => println("timed out")
  refused => println("refused")
  all     => println(all.join(" "))
}
```

Parallelism is fork-join over the sendability substrate: a linear value is sendable by construction and an immutable value shareable, so race-freedom is static. The pooled combinators sit behind their admission round and are absent from the surface meanwhile: every collection transform runs sequentially, mapping and folding in input order on one thread, and a program written against that sequential contract stays deterministic and replayable when the parallel tier returns.

Shared state between fibers is one shape, the bounded channel: no lock, mutex, or atomic exists, the window discipline already making cross-fiber shared mutation unrepresentable. `chan[t](cap)` is the one type application taking a value argument — the bound, a channel being one opaque word — with `send(x)` answering unit and `recv()` the payload; a send onto a full channel and a receive from an empty one park in the channel's own waiter queue, the waking peer the resumer, no reactor interest and no deadline. The payload rides its whole word span (a multi-word record or tuple crosses whole, and a deinit-carrying payload stages its hook fact beside the span at the send, fired once at whichever door ends the wait: the delivery, the never-delivered channel's death, a cut or deadline-cut sender, or the teardown drain), a negative bound traps, and a zero bound is the rendezvous: a send parks its staged payload until a receive takes it whole, a receive parks until a send pairs directly, the buffer never holding an element. A program whose every fiber waits on a channel no live fiber serves is the honest deadlock the stall guard reports.

```ts
const ch = chan[int](1)
const _ = nursery {
  spawn { println("woke ${ch.recv()}") }   // parks empty; the sibling's send resumes it
  spawn { ch.send(42) }
}
```

```ts
struct freed: ~Copyable {
  id: int
  deinit { println("free ${self.id}") }
}

const ch = chan[freed](0)                 // the rendezvous: the send parks its staged payload
const _ = nursery {
  spawn { const taken = ch.recv() }        // the delivery fires the hook once, in the receiver's scope
  spawn { ch.send(freed { id: 5 }) }
}
```

Cancellation is nursery-scoped and cooperative: an explicit cancel terminates a yielding child at its next resume, so a linear consume is never interrupted mid-flight, and teardown walks the kept frames with each deinit firing exactly once, `defer` (scope-exit sugar, non-normative) in teardown. The timer capability: `time()` the wall clock, `mono()` monotonic nanoseconds against a process-fixed origin (differences measure elapsed), `sleep(nanos)` parking the calling fiber; `thunks.firstof()` answers the first arrival of a raced thunk list and `thunks.interleave()` collects in arrival order, both @std members over the timer capability and the bounded channel, and `thunks.select(nanos)` bounds that race with one deadline — the first arrival, or the race's own `race_err` when no candidate answer lands in time, so a thunk that honestly answers the io taxonomy's own `timed_out` keeps that member instead of reading as the race's expiry, the losers cut at their parks with their kept deinits firing, an empty candidate set the honest deadlock the stall guard reports.

```ts
fn slow() -> string {
  sleep(10_000_000)
  "slow"
}
fn quick() -> string {
  sleep(1_000_000)
  "quick"
}

println("first ${[slow, quick].firstof()}")            // the first arrival
println("all ${[slow, quick].interleave().join(",")}") // the arrival order
const bounded = [slow, quick].select(20_000_000)
println("bounded ${bounded.ok((s: string) => s).err((_) => "race expired")}")
```

`timeout(nanos, thunk)` races the thunk against the deadline and answers `t | timed_out` — the deadline is the io taxonomy's own member, so `?`, `.err`, and `match` handle it and a losing racer is cut at its park with its kept deinits firing; supervision is a library pattern.

## The runtime

Execution is three tiers over one shared lowering: a typed register VM with unboxed slots, a copy-and-patch JIT, and Cranelift/wasm on demand. Tail calls are a spec-level guarantee, self and mutual, in every tier: the stack never grows at any call depth. Memory is precise reference counting with block reuse and a bounded cycle collector, over per-frame bump arenas — zero write barriers, no moving GC — and static typing deletes hidden classes, inline-cache guards, and deoptimization frames from the data path.

## What is deliberately absent

Deliberately absent, each a recorded refusal: truthiness (boolean contexts are bool-typed, nothing is coerced), the `or` operator (one word overloaded across fallback, early exit, loop control, and union coalescing; the extraction family replaces it), chained comparisons (`a < b < c` is not an expression), comprehensions (the combinator surface covers them), inheritance (structs compose and traits carry behavior), expression-evaluating defaults (defaults are literal-only), `any` (inference failure is a compile error), and macros (comptime plus static reflection, so hygiene is structural).

Also permanently excluded: user-defined operators, `Deref`-style coercions, subscript slicing sugar, vararg/spread packing, and word-form operators beyond `in` and `is`.

Deferred, recorded, not promised — additive valves that enter only after the core is stable and must re-fit this file: `|>`, anonymous record literals (the map literal rides this reservation; builder calls interim), `@` binders, `??` on `t | none`, `?.` desugar, `throws(...)` sugar, user-defined handlers, labeled break/continue, and `it` shorthand.

That is the whole language. The explainability budget is the contract: any proposal that cannot re-fit this tutorial does not belong in DreamScript.
