#!/usr/bin/env python3
"""Honest same-spec benchmark: pulse program in Nadi vs Rust vs Blood.
Method: median wall time of N process launches (startup + run + print),
measured on this machine. Nadi is a tree-walking interpreter, so it is
expected to lose on raw run speed; the numbers say by how much."""
import statistics, subprocess, sys, time, os

def median_ms(cmd, n=100, cwd=None):
    times = []
    for _ in range(n):
        t0 = time.perf_counter()
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, cwd=cwd, check=True)
        times.append((time.perf_counter() - t0) * 1000)
    return statistics.median(times)

home = os.path.expanduser("~")
rows = [
    ("Nadi 0.1.0 (interpreter, check+run)", [f"{home}/workspace/nadi-lang/target/release/nadi", "run", "examples/pulse.nadi"], f"{home}/workspace/nadi-lang"),
    ("Rust 1.101 (native binary)", [f"{home}/workspace/blood-rust-polyglot-starter/rust/target/release/blood-pulse-rust"], None),
    ("Blood 0.0.29 (native binary)", ["/tmp/blood-pulse-bin"], None),
]
for name, cmd, cwd in rows:
    print(f"{name}: median {median_ms(cmd, 100, cwd):.2f} ms over 100 launches")

# check-time comparison (single spec file each)
checks = [
    ("nadi check (uncached)", ["bash", "-c", "rm -rf .nadi-cache && ./target/release/nadi check examples/pulse.nadi"], f"{home}/workspace/nadi-lang"),
    ("nadi check (cached)", ["./target/release/nadi", "check", "examples/pulse.nadi"], f"{home}/workspace/nadi-lang"),
    ("blood check", [f"{home}/.blood/bin/blood", "check"], f"{home}/workspace/blood-rust-polyglot-starter/blood"),
    ("cargo check (rust twin)", [f"{home}/.cargo/bin/cargo", "check", "-q"], f"{home}/workspace/blood-rust-polyglot-starter/rust"),
]
for name, cmd, cwd in checks:
    print(f"{name}: median {median_ms(cmd, 20, cwd):.2f} ms over 20 runs")
