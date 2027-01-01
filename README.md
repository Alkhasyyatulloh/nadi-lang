![Nadi banner](assets/banner.png)

# Nadi

[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
[![Version](https://img.shields.io/badge/nadi-0.1.0-violet.svg)](#)
[![Implementation](https://img.shields.io/badge/implemented%20in-Rust%20std--only-orange.svg)](#)
[![Tests](https://img.shields.io/badge/tests-20%20Rust%20%2B%205%20Nadi-brightgreen.svg)](#verified-results)
[![Diagnostics](https://img.shields.io/badge/diagnostics-JSON%20for%20agents-blue.svg)](#agent-friendly-diagnostics)

**Nadi** (Indonesian for *pulse*) is a small, agent-first programming language
built to combine the best ideas of [Blood](https://github.com/anomalyco/blood)
and [Rust](https://www.rust-lang.org/) in one tiny, readable core:
**typed effects, refinement types, algebraic data types with exhaustive
pattern matching, and ownership with move semantics** — plus diagnostics
designed so an AI coding agent can fix its own mistakes from the error alone.

![Animated demo](demo.gif)

> **Honest scope:** Nadi v0.1.0 is an experiment, not a Blood/Rust replacement.
> It is a tree-walking interpreter with a tiny stdlib. It does **not** compile
> to native code and loses on raw run speed (measured below). Where it aims to
> be ahead is the *combination* in one small core: effects + refinements +
> ownership + exhaustive ADT match + machine-readable diagnostics with
> suggested fixes, checkable in well under a millisecond on small files.

## Quick start

```sh
cargo build --release
./target/release/nadi run examples/pulse.nadi
# nadi-pulse pages=22 score=849

./target/release/nadi test examples/pulse.nadi
# test "pagination rounds up" ... ok
# test "pulse score is capped" ... ok
# 2 passed, 0 failed

./target/release/nadi check examples/pulse.nadi   # incremental cache in .nadi-cache/
./target/release/nadi repl                        # interactive REPL
./target/release/nadi fmt examples/pulse.nadi     # formatter (add --write to save)
```

![Visual guide](assets/guide.png)

Full walkthrough: [docs/guide.md](docs/guide.md)

## The language in one screen

```nadi
type Shape = Circle(Int) | Rect(Int, Int) | Dot

fn area(s: Shape) -> Int {
    match s {
        Circle(r) => 3 * r * r,
        Rect(w, h) => w * h,
        Dot => 0,
    }
}

// Refinements: per_page can never be 0, so no defensive branch is needed.
fn page_count(rows: NonNegative, per_page: Positive) -> Int {
    (rows + per_page - 1) / per_page
}

// Typed effects: this function declares it touches io. Forget it -> E-EFFECT.
fn main() needs { io } {
    print("pages=${page_count(535, 25)} area=${area(Rect(6, 7))}")
}

test "areas" {
    assert(area(Rect(6, 7)) == 42)
}
```

## Features (all verified by tests)

| Feature | How it works | Error code |
|---|---|---|
| Typed effects | `fn f() needs { io, time }`, enforced transitively through calls | `E-EFFECT` |
| Refinement types | `Positive`, `NonNegative`, `Percent` — literals checked statically, other values guarded at runtime | `E-REFINE` |
| ADT + pattern matching | `type Shape = Circle(Int) \| Dot`, nested patterns, exhaustiveness checked | `E-MATCH` |
| Ownership | `Text`/`List`/ADT move, `Int`/`Bool` copy, borrow-by-default params, `move` params, `clone` | `E-OWN` |
| Immutability | `let` vs `let mut`, assignment to immutable rejected | `E-MUT` |
| Agent diagnostics | stable code + span + caret + suggested fix, `--json` machine-readable | all |
| Did-you-mean | unknown names suggest the closest declared name | `E-NAME` |
| Incremental check cache | content-hash cache in `.nadi-cache/`, cached re-checks are near-instant | — |
| Built-in test runner | `test "name" { assert(...) }` blocks, `nadi test` | `E-ASSERT` |
| REPL + formatter | persistent `let` bindings; idempotent indentation formatter | — |
| Lists + interpolation | `[1, 2, 3]`, `xs[i]`, `len`, `push`, `"score=${score}"` | `E-RUN` |

## Agent-friendly diagnostics

Every error carries a stable code, an exact span, and a concrete fix:

```text
error[E-EFFECT]: `print` needs effect `io`, which this function does not declare
  --> bad.nadi:1:13
   |
  1 | fn main() { print("hi") }
   |             ^
   = help: declare it: fn ... needs { io } — effects are part of the signature, like Blood's `needs`
```

With `--json`, the same diagnostic is one machine-readable object an agent
can parse and act on without scraping prose:

```json
[{"code":"E-EFFECT","message":"`print` needs effect `io`, which this function does not declare","file":"bad.nadi","line":1,"col":13,"suggestion":"declare it: fn ... needs { io } — effects are part of the signature, like Blood's `needs`"}]
```

## Architecture

![Architecture diagram](assets/architecture.png)

One std-only Rust binary, zero dependencies: lexer → parser → checker
(types, effects, refinements, ownership, exhaustiveness) → tree-walking
interpreter with runtime refinement guards.

## Nadi vs Blood vs Rust — honest scorecard

![Comparison](assets/comparison.png)

| | Nadi 0.1.0 | Blood 0.0.29 | Rust 1.101 |
|---|---|---|---|
| Status | experiment | pre-alpha | stable |
| Effects in signature | ✅ `needs { io, time }` | ✅ `needs` | ❌ convention |
| Refinement types | ✅ built-in three | ✅ | ⚠️ newtypes/manual |
| Ownership | ✅ move + clone | ✅ no lifetimes | ✅ borrow checker |
| ADT exhaustive match | ✅ | ✅ | ✅ |
| JSON diagnostics + fix | ✅ | agent-oriented | human-first |
| Native code | ❌ interpreter | ✅ LLVM | ✅ LLVM |
| Stdlib / ecosystem | tiny (6 builtins) | batteries included | huge |
| Generics / traits | ❌ | ✅ | ✅ |

## Measured benchmark (same spec, this machine)

Same pulse program (`pages=22 score=849`) in all three languages.
Method: median wall time of 100 process launches (startup + run + print),
`bench/bench.py`, measured 1 Jan 2027 on the build VM. Reproduce it yourself;
your numbers will differ.

| Program | Median launch + run |
|---|---|
| Blood 0.0.29 native binary | 0.97 ms |
| Rust 1.101 native binary | 1.22 ms |
| **Nadi 0.1.0 (check + interpret)** | **1.64 ms** |

Nadi loses on run speed, as expected for an interpreter. On *checking* this
small spec it is ahead, because there is almost nothing to load:

| Check | Median of 20 |
|---|---|
| **nadi check (cached)** | **1.19 ms** |
| nadi check (uncached) | 4.98 ms |
| blood check | 8.65 ms |
| cargo check (Rust twin) | 23.68 ms |

## Examples

| File | Shows |
|---|---|
| [examples/pulse.nadi](examples/pulse.nadi) | refinements, same spec/output as the Blood+Rust twin |
| [examples/shapes.nadi](examples/shapes.nadi) | ADT, exhaustive match, lists, loops |
| [examples/effects.nadi](examples/effects.nadi) | typed effects `io` + `time`, pure vs effectful |
| [examples/ownership.nadi](examples/ownership.nadi) | borrow, `move`, `clone` |

## Verified results

Measured on the build machine, 1 Jan 2027:

- `cargo test --release` — **20 passed, 0 failed** (checker, interpreter, formatter, diagnostics)
- `nadi test` on the four examples — **5 passed, 0 failed**
- `nadi run examples/pulse.nadi` — `nadi-pulse pages=22 score=849`
  (identical output to the Blood and Rust twins)
- REPL: `let x = 40` then `x + 2` → `42`
- Check cache: first check 0.37 ms, cached re-check reported as cached

## Project structure

```text
nadi-lang/
├── src/
│   ├── main.rs      CLI: run / check / test / fmt / repl + Rust test suite
│   ├── lexer.rs     tokens with spans, ${...} interpolation
│   ├── parser.rs    AST parser (fn / type / test / match / if-expressions)
│   ├── ast.rs       types, refinements, declarations
│   ├── check.rs     types, effects, refinements, ownership, exhaustiveness
│   ├── interp.rs    tree-walking interpreter + refinement guards
│   └── diag.rs      agent-friendly diagnostics (text + JSON)
├── examples/        pulse · shapes · effects · ownership (.nadi, with tests)
├── bench/bench.py   honest same-spec benchmark vs Blood and Rust
├── assets/          banner · architecture · comparison · guide (original panels)
├── docs/guide.md    step-by-step visual guide
├── tools/make_assets.py
└── demo.gif         animated terminal demo
```

## Roadmap

- [ ] Bytecode VM (close the run-speed gap honestly, step by step)
- [ ] Generics for ADT + functions
- [ ] User-defined refinement predicates (`Int where x > 0`)
- [ ] Modules + a small stdlib (text, list, math)
- [ ] Language server reusing the JSON diagnostics

## FAQ

**Is Nadi faster than Blood or Rust?**
No. It is an interpreter; the measured table above shows it losing on run
speed and winning only on tiny-file check latency. Anyone claiming otherwise
for v0.1.0 is selling something.

**Why build it then?**
To explore one specific combination — effects + refinements + ownership +
exhaustive ADT match + agent-actionable diagnostics — in a core small enough
to read in an afternoon, with every feature proven by a test.

**Can I use it in production?**
No. Use Rust. Play with Nadi, read the checker, steal the diagnostic format.

## Donate

If this experiment taught you something, you can support the author:
**PayPal: alkhasyatulloh14@gmail.com**

## Attribution

- Inspired by [Blood](https://github.com/anomalyco/blood) by Anomaly
  (typed `needs` effects, agent-first design) and
  [Rust](https://www.rust-lang.org/) (ownership, ADT match, diagnostics).
  Nadi is an independent experiment, not affiliated with either project.
- Implemented in std-only Rust; visuals generated with Pillow
  (`tools/make_assets.py`), all original.

## License

MIT — see [LICENSE](LICENSE).
