# Nadi visual guide — zero to running in 3 steps

![Visual guide](../assets/guide.png)

Original panels, not screenshots. Every command below is exact and every
output was verified on the build machine (1 Jan 2027).

## Step 1 — Build

```sh
git clone https://github.com/Alkhasyyatulloh/nadi-lang
cd nadi-lang
cargo build --release
./target/release/nadi --version
# nadi 0.1.0
```

Requires a Rust toolchain (built and tested with cargo/rustc 1.101.0).
Zero dependencies — the whole language is std-only Rust.

## Step 2 — Write + check

Create `halo.nadi`:

```nadi
fn main() needs { io } {
    print("halo")
}
```

```sh
./target/release/nadi check halo.nadi
# check ok (0.37 ms) — halo.nadi
./target/release/nadi check halo.nadi
# check ok (cached, 0.00 ms) — halo.nadi
```

Forget `needs { io }` and the checker stops you with a fix you can apply
verbatim — try `./target/release/nadi check halo.nadi --json` to see the
machine-readable form an AI agent would consume.

## Step 3 — Run + test

```sh
./target/release/nadi run examples/pulse.nadi
# nadi-pulse pages=22 score=849

./target/release/nadi test examples/pulse.nadi
# test "pagination rounds up" ... ok
# test "pulse score is capped" ... ok
# 2 passed, 0 failed

./target/release/nadi run examples/shapes.nadi
# circle r=2 area=12
# rect 6x7 area=42
# dot area=0
# total area=54

./target/release/nadi repl
# nadi> let x = 40
# nadi> x + 2
# 42
```

Next: read [examples/effects.nadi](../examples/effects.nadi) and
[examples/ownership.nadi](../examples/ownership.nadi), then break them on
purpose — delete a match arm, drop an effect, use a moved value — and read
the diagnostics. That is the point of Nadi.
