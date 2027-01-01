//! Nadi — a small agent-first programming language.
//! Typed effects, refinement types, ADT pattern matching with
//! exhaustiveness checking, ownership (move semantics), agent-friendly
//! diagnostics with suggested fixes, built-in test runner, formatter,
//! REPL, and an incremental check cache. Std-only Rust implementation.

mod ast;
mod check;
mod diag;
mod interp;
mod lexer;
mod parser;

use diag::Diag;
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::time::Instant;

fn load(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))
}

fn report(diag: &Diag, src: &str, file: &str, json: bool) {
    if json {
        println!("[{}]", diag.to_json(file));
    } else {
        eprint!("{}", diag.render(src, file));
    }
}

fn parse_and_check(src: &str) -> Result<ast::Program, Diag> {
    let prog = parser::parse(src)?;
    check::check(&prog)?;
    Ok(prog)
}

/// FNV-1a hash for the incremental check cache.
fn fnv(src: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in src.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn cmd_check(path: &str, json: bool) -> ExitCode {
    let src = match load(path) { Ok(s) => s, Err(e) => { eprintln!("{}", e); return ExitCode::FAILURE; } };
    let cache_dir = std::path::Path::new(".nadi-cache");
    let cache_file = cache_dir.join(format!("{:016x}.ok", fnv(&src)));
    let start = Instant::now();
    if cache_file.exists() {
        if json {
            println!("{{\"ok\":true,\"cached\":true,\"micros\":{}}}", start.elapsed().as_micros());
        } else {
            println!("check ok (cached, {:.2} ms) — {}", start.elapsed().as_secs_f64() * 1000.0, path);
        }
        return ExitCode::SUCCESS;
    }
    match parse_and_check(&src) {
        Ok(_) => {
            let _ = std::fs::create_dir_all(cache_dir);
            let _ = std::fs::write(&cache_file, "ok\n");
            if json {
                println!("{{\"ok\":true,\"cached\":false,\"micros\":{}}}", start.elapsed().as_micros());
            } else {
                println!("check ok ({:.2} ms) — {}", start.elapsed().as_secs_f64() * 1000.0, path);
            }
            ExitCode::SUCCESS
        }
        Err(d) => { report(&d, &src, path, json); ExitCode::FAILURE }
    }
}

fn cmd_run(path: &str, json: bool) -> ExitCode {
    let src = match load(path) { Ok(s) => s, Err(e) => { eprintln!("{}", e); return ExitCode::FAILURE; } };
    let prog = match parse_and_check(&src) {
        Ok(p) => p,
        Err(d) => { report(&d, &src, path, json); return ExitCode::FAILURE; }
    };
    let mut it = interp::Interp::new(&prog);
    match it.run_main() {
        Ok(_) => ExitCode::SUCCESS,
        Err(d) => { report(&d, &src, path, json); ExitCode::FAILURE }
    }
}

fn cmd_test(path: &str, json: bool) -> ExitCode {
    let src = match load(path) { Ok(s) => s, Err(e) => { eprintln!("{}", e); return ExitCode::FAILURE; } };
    let prog = match parse_and_check(&src) {
        Ok(p) => p,
        Err(d) => { report(&d, &src, path, json); return ExitCode::FAILURE; }
    };
    let mut it = interp::Interp::new(&prog);
    let results = it.run_tests(&prog);
    let mut failed = 0;
    for (name, r) in &results {
        match r {
            Ok(()) => println!("test \"{}\" ... ok", name),
            Err(d) => {
                failed += 1;
                println!("test \"{}\" ... FAILED", name);
                eprint!("{}", d.render(&src, path));
            }
        }
    }
    println!("{} passed, {} failed", results.len() - failed, failed);
    if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Formatter v0.1: canonical 4-space indentation by brace depth,
/// preserving comments and line content exactly. Idempotent.
fn format_src(src: &str) -> Result<String, Diag> {
    parser::parse(src)?;
    let mut out = String::new();
    let mut depth: i32 = 0;
    let mut blanks = 0;
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() {
            blanks += 1;
            if blanks <= 1 && !out.is_empty() { out.push('\n'); }
            continue;
        }
        blanks = 0;
        let dedent = if line.starts_with('}') { 1 } else { 0 };
        let indent = (depth - dedent).max(0) as usize;
        out.push_str(&"    ".repeat(indent));
        out.push_str(line);
        out.push('\n');
        let mut in_str = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => in_str = !in_str,
                '/' if !in_str && chars.peek() == Some(&'/') => break,
                '{' if !in_str => depth += 1,
                '}' if !in_str => depth -= 1,
                _ => {}
            }
        }
        if depth < 0 { depth = 0; }
    }
    Ok(out)
}

fn cmd_fmt(path: &str, write: bool) -> ExitCode {
    let src = match load(path) { Ok(s) => s, Err(e) => { eprintln!("{}", e); return ExitCode::FAILURE; } };
    match format_src(&src) {
        Ok(formatted) => {
            if write {
                if let Err(e) = std::fs::write(path, &formatted) {
                    eprintln!("cannot write {}: {}", path, e);
                    return ExitCode::FAILURE;
                }
                println!("formatted {}", path);
            } else {
                print!("{}", formatted);
            }
            ExitCode::SUCCESS
        }
        Err(d) => { eprint!("{}", d.render(&src, path)); ExitCode::FAILURE }
    }
}

fn cmd_repl() -> ExitCode {
    println!("Nadi REPL — type expressions or `let x = ...`, Ctrl-D to exit.");
    let stdin = std::io::stdin();
    let prog = ast::Program::default();
    let mut it = interp::Interp::new(&prog);
    let mut env: Vec<HashMap<String, interp::Value>> = vec![HashMap::new()];
    loop {
        print!("nadi> ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let line = line.trim();
        if line.is_empty() { continue; }
        // try as a block of statements with optional tail expression
        match parser::Parser::new(line).and_then(|mut p| p.repl_chunk()) {
            Ok(block) => {
                let has_tail = block.tail.is_some();
                match it.block_top(&block, &mut env) {
                    Ok(v) => {
                        if has_tail && v != interp::Value::Unit {
                            println!("{}", v.show());
                        }
                    }
                    Err(d) => eprint!("{}", d.render(line, "<repl>")),
                }
            }
            Err(d) => eprint!("{}", d.render(line, "<repl>")),
        }
    }
    ExitCode::SUCCESS
}

fn usage() {
    eprintln!("nadi 0.1.0 — agent-first language with typed effects, refinements, ADT match, ownership");
    eprintln!("usage:");
    eprintln!("  nadi run   <file.nadi> [--json]   check + run main()");
    eprintln!("  nadi check <file.nadi> [--json]   static check (incremental cache in .nadi-cache/)");
    eprintln!("  nadi test  <file.nadi>            run test blocks");
    eprintln!("  nadi fmt   <file.nadi> [--write]  format source");
    eprintln!("  nadi repl                         interactive REPL");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let json = args.iter().any(|a| a == "--json");
    match args.get(1).map(|s| s.as_str()) {
        Some("run") => match args.get(2) { Some(p) => cmd_run(p, json), None => { usage(); ExitCode::FAILURE } },
        Some("check") => match args.get(2) { Some(p) => cmd_check(p, json), None => { usage(); ExitCode::FAILURE } },
        Some("test") => match args.get(2) { Some(p) => cmd_test(p, json), None => { usage(); ExitCode::FAILURE } },
        Some("fmt") => match args.get(2) {
            Some(p) => cmd_fmt(p, args.iter().any(|a| a == "--write")),
            None => { usage(); ExitCode::FAILURE }
        },
        Some("repl") => cmd_repl(),
        Some("--version") | Some("version") => { println!("nadi 0.1.0"); ExitCode::SUCCESS }
        _ => { usage(); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_src(src: &str) -> Result<String, Diag> {
        let prog = parse_and_check(src)?;
        let mut it = interp::Interp::new(&prog);
        it.run_main()?;
        Ok(it.output)
    }
    fn check_err(src: &str) -> Diag {
        parse_and_check(src).unwrap_err()
    }

    #[test]
    fn pulse_example_matches_blood_and_rust() {
        let out = run_src(r#"
            fn page_count(rows: NonNegative, per_page: Positive) -> Int {
                (rows + per_page - 1) / per_page
            }
            fn pulse_score(views: NonNegative, likes: NonNegative, shares: NonNegative) -> NonNegative {
                let raw = views / 100 + likes * 3 + shares * 10
                if raw > 1000 { 1000 } else { raw }
            }
            fn main() needs { io } {
                print("nadi-pulse pages=${page_count(535, 25)} score=${pulse_score(41900, 120, 7)}")
            }
        "#).unwrap();
        // Identical spec and output to the Blood/Rust twin in blood-rust-polyglot-starter.
        assert_eq!(out, "nadi-pulse pages=22 score=849\n");
    }

    #[test]
    fn adt_match_exhaustive() {
        let out = run_src(r#"
            type Shape = Circle(Int) | Rect(Int, Int) | Dot
            fn area(s: Shape) -> Int {
                match s {
                    Circle(r) => 3 * r * r,
                    Rect(w, h) => w * h,
                    Dot => 0,
                }
            }
            fn main() needs { io } { print(area(Rect(6, 7)) + area(Circle(2)) + area(Dot)) }
        "#).unwrap();
        assert_eq!(out, "54\n");
    }

    #[test]
    fn non_exhaustive_match_rejected_with_suggestion() {
        let d = check_err(r#"
            type Shape = Circle(Int) | Dot
            fn area(s: Shape) -> Int { match s { Circle(r) => r } }
        "#);
        assert_eq!(d.code, "E-MATCH");
        assert!(d.suggestion.unwrap().contains("Dot"));
    }

    #[test]
    fn effect_must_be_declared() {
        let d = check_err(r#"fn main() { print("hi") }"#);
        assert_eq!(d.code, "E-EFFECT");
        assert!(d.suggestion.unwrap().contains("needs { io }"));
    }

    #[test]
    fn effect_propagates_through_calls() {
        let d = check_err(r#"
            fn greet() needs { io } { print("hi") }
            fn main() { greet() }
        "#);
        assert_eq!(d.code, "E-EFFECT");
    }

    #[test]
    fn refinement_literal_checked_statically() {
        let d = check_err(r#"
            fn page_count(rows: NonNegative, per_page: Positive) -> Int { rows / per_page }
            fn main() needs { io } { print(page_count(10, 0)) }
        "#);
        assert_eq!(d.code, "E-REFINE");
    }

    #[test]
    fn refinement_guarded_at_runtime() {
        let prog = parse_and_check(r#"
            fn page_count(rows: NonNegative, per_page: Positive) -> Int { rows / per_page }
            fn main() needs { io } {
                let mut p = 5
                p = p - 5
                print(page_count(10, p))
            }
        "#).unwrap();
        let mut it = interp::Interp::new(&prog);
        let d = it.run_main().unwrap_err();
        assert_eq!(d.code, "E-REFINE");
    }

    #[test]
    fn use_after_move_rejected() {
        let d = check_err(r#"
            fn main() needs { io } {
                let a = "hello"
                let b = a
                print(a)
            }
        "#);
        assert_eq!(d.code, "E-OWN");
        assert!(d.suggestion.unwrap().contains("clone a"));
    }

    #[test]
    fn clone_avoids_move() {
        let out = run_src(r#"
            fn main() needs { io } {
                let a = "hello"
                let b = clone a
                print(a + b)
            }
        "#).unwrap();
        assert_eq!(out, "hellohello\n");
    }

    #[test]
    fn borrow_param_does_not_move() {
        let out = run_src(r#"
            fn shout(s: Text) -> Text { s + "!" }
            fn main() needs { io } {
                let a = "hey"
                print(shout(a) + a)
            }
        "#).unwrap();
        assert_eq!(out, "hey!hey\n");
    }

    #[test]
    fn move_param_takes_ownership() {
        let d = check_err(r#"
            fn consume(move s: Text) -> Int { len(s) }
            fn main() needs { io } {
                let a = "hey"
                print(consume(a))
                print(a)
            }
        "#);
        assert_eq!(d.code, "E-OWN");
    }

    #[test]
    fn unknown_name_suggests_closest() {
        let d = check_err(r#"
            fn main() needs { io } {
                let score = 10
                print(scorre)
            }
        "#);
        assert_eq!(d.code, "E-NAME");
        assert!(d.suggestion.unwrap().contains("score"));
    }

    #[test]
    fn lists_and_while_loop() {
        let out = run_src(r#"
            fn main() needs { io } {
                let mut xs = [1, 2, 3]
                xs = push(xs, 4)
                let mut total = 0
                let mut i = 0
                while i < len(xs) {
                    total = total + xs[i]
                    i = i + 1
                }
                print(total)
            }
        "#).unwrap();
        assert_eq!(out, "10\n");
    }

    #[test]
    fn recursion_and_if_expression() {
        let out = run_src(r#"
            fn fib(n: NonNegative) -> Int {
                if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
            }
            fn main() needs { io } { print(fib(15)) }
        "#).unwrap();
        assert_eq!(out, "610\n");
    }

    #[test]
    fn immutable_assignment_rejected() {
        let d = check_err(r#"
            fn main() needs { io } {
                let x = 1
                x = 2
            }
        "#);
        assert_eq!(d.code, "E-MUT");
    }

    #[test]
    fn type_mismatch_rejected() {
        let d = check_err(r#"
            fn f(x: Int) -> Int { x }
            fn main() needs { io } { print(f("nope")) }
        "#);
        assert_eq!(d.code, "E-TYPE");
    }

    #[test]
    fn division_by_zero_is_diagnostic_not_panic() {
        let prog = parse_and_check(r#"
            fn main() needs { io } {
                let mut z = 1
                z = z - 1
                print(10 / z)
            }
        "#).unwrap();
        let mut it = interp::Interp::new(&prog);
        assert_eq!(it.run_main().unwrap_err().code, "E-RUN");
    }

    #[test]
    fn formatter_is_idempotent() {
        let src = "fn main() needs { io } { let x=1+2 print(x) }";
        let once = format_src(src).unwrap();
        let twice = format_src(&once).unwrap();
        assert_eq!(once, twice);
        assert!(once.contains("fn main() needs {"));
    }

    #[test]
    fn json_diagnostic_shape() {
        let d = check_err(r#"fn main() { print("hi") }"#);
        let j = d.to_json("x.nadi");
        assert!(j.contains("\"code\":\"E-EFFECT\""));
        assert!(j.contains("\"suggestion\""));
    }

    #[test]
    fn nested_adt_patterns() {
        let out = run_src(r#"
            type Option = Some(Int) | None
            type Wrap = Box(Option) | Empty
            fn unwrap_or(w: Wrap, fallback: Int) -> Int {
                match w {
                    Box(Some(v)) => v,
                    Box(None) => fallback,
                    Empty => fallback,
                }
            }
            fn main() needs { io } { print(unwrap_or(Box(Some(41)), 0) + 1) }
        "#).unwrap();
        assert_eq!(out, "42\n");
    }
}
