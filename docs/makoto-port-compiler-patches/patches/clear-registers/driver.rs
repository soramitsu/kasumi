//! Reviewer's driver: the emitter of one source tree, without packages or proofs.
//!   drv emit SRC.mkt [v1]           -> JSON {release:{source,header,rust_inline}, checked:{...}}
//!   drv core DIR                    -> for each DIR/*.json (Core programs) print name + emission JSON hash lines
//!   drv coremut SRC.mkt FN FIELD    -> set a flag on function FN of the Core, then emit (validated)
//!   drv interp SRC.mkt FN < cases   -> interpreter results, one per line
use makoto_cgen::{emit_library_bundle, target::Target, Mode};
use makoto_core::{FnId, Program, Ty};
use makoto_front::{check_linked_package_as, LanguageProfile, Options};
use makoto_interp::{Interpreter, Outcome, Value};
use serde_json::json;
use std::collections::BTreeSet;
use std::io::Read;

fn load(path: &str, v1: bool) -> Program {
    let src = std::fs::read(path).unwrap();
    let options = Options { package: "r".into(), granted: None };
    check_linked_package_as(
        if v1 { LanguageProfile::V0_1 } else { LanguageProfile::V0_2 },
        &[("src/main.mkt", &src)], &options, &[],
    ).unwrap_or_else(|d| { eprintln!("FRONT {d:?}"); std::process::exit(3) }).program
}

fn bundle(p: &Program, mode: Mode, modules: &BTreeSet<String>) -> serde_json::Value {
    match emit_library_bundle(p, mode, modules, Target::Portable) {
        Ok(b) => json!({"source": b.source, "header": b.header, "rust_inline": b.rust_inline,
                        "arm64": b.arm64, "metal": b.metal}),
        Err(e) => json!({"error": format!("{e:?}")}),
    }
}

fn both(p: &Program) -> serde_json::Value {
    let modules: BTreeSet<String> = p.fns.iter().map(|f| f.name.module.to_string()).collect();
    json!({"release": bundle(p, Mode::Release, &modules), "checked": bundle(p, Mode::Checked, &modules)})
}

fn calls(v: &serde_json::Value, visit: &mut impl FnMut(usize)) {
    match v {
        serde_json::Value::Object(m) => {
            if let Some(serde_json::Value::Object(c)) = m.get("Call") {
                if let Some(id) = c.get("callee").and_then(|c| c.get("Fn")).and_then(|x| x.as_u64()) { visit(id as usize); }
            }
            for x in m.values() { calls(x, visit); }
        }
        serde_json::Value::Array(a) => for x in a { calls(x, visit); },
        _ => {}
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a[0].as_str() {
        "emit" => println!("{}", both(&load(&a[1], a.get(2).is_some_and(|x| x == "v1")))),
        "corejson" => println!("{}", serde_json::to_string(&load(&a[1], false)).unwrap()),
        "coremut" => {
            let mut p = load(&a[1], false);
            let f = p.fns.iter_mut().find(|f| f.name.name == a[2]).unwrap();
            match a[3].as_str() {
                "partial" => f.partial = true,
                "clear" => f.clear_registers = true,
                "inline" => f.inline_always = true,
                "trait" => f.trait_contract = Some(serde_json::from_str(&a[4]).unwrap()),
                other => panic!("{other}"),
            }
            println!("{}", both(&p));
        }
        "emitcore" => {
            // Each argument is a Core program. Output one line of JSON for each.
            let mut names: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).collect();
            names.sort();
            for n in names {
                let text = std::fs::read_to_string(&n).unwrap();
                let mut d = serde_json::Deserializer::from_str(&text);
                d.disable_recursion_limit();
                let p: Program = serde::Deserialize::deserialize(&mut d).unwrap_or_else(|e| panic!("{n:?} {e}"));
                println!("{}", json!({"name": n.file_name().unwrap().to_str().unwrap(), "out": both(&p)}));
            }
        }
        "clear" => {
            // Mark each function of each Core program in turn. Count inline definitions that reach the marked function,
            // definitions that changed although they do not, and calls missing from the release and checked C.
            let mut names: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).collect();
            names.sort();
            let (mut programs, mut marks, mut refused, mut absorbed, mut left_out, mut changed) = (0, 0, 0, 0, 0, 0);
            let mut absorbing = std::collections::BTreeSet::new();
            for n in &names {
                let text = std::fs::read_to_string(n).unwrap();
                let mut d = serde_json::Deserializer::from_str(&text);
                d.disable_recursion_limit();
                let p: Program = serde::Deserialize::deserialize(&mut d).unwrap();
                let modules: BTreeSet<String> = p.fns.iter().map(|f| f.name.module.to_string()).collect();
                let Ok(open) = emit_library_bundle(&p, Mode::Release, &modules, Target::Portable) else { continue };
                programs += 1;
                let callees: Vec<BTreeSet<usize>> = p.fns.iter().map(|f| {
                    let mut out = BTreeSet::new();
                    if let Some(b) = &f.body { calls(&serde_json::to_value(b).unwrap(), &mut |id| { out.insert(id); }); }
                    out
                }).collect();
                let sites: Vec<Vec<usize>> = p.fns.iter().map(|f| {
                    let mut out = Vec::new();
                    if let Some(b) = &f.body { calls(&serde_json::to_value(b).unwrap(), &mut |id| out.push(id)); }
                    out
                }).collect();
                for g in 0..p.fns.len() {
                    if p.fns[g].body.is_none() || p.fns[g].inline_always || p.entry == Some(FnId(g as u32)) { continue; }
                    let mut q = p.clone();
                    q.fns[g].clear_registers = true;
                    let Ok(b) = emit_library_bundle(&q, Mode::Release, &modules, Target::Portable) else { refused += 1; continue };
                    marks += 1;
                    for (i, f) in p.fns.iter().enumerate() {
                        let name = makoto_cgen::public_symbol(&p.package, &f.name);
                        let (Some(old), new) = (open.rust_inline.get(&name), b.rust_inline.get(&name)) else { continue };
                        let mut seen = BTreeSet::from([i]); let mut todo = vec![i];
                        while let Some(x) = todo.pop() { for &y in &callees[x] { if seen.insert(y) { todo.push(y); } } }
                        if seen.contains(&g) { if new.is_some() { absorbed += 1; absorbing.insert((n.clone(), f.name.to_string(), g)); } else { left_out += 1; } }
                        else if new != Some(old) { changed += 1; println!("CHANGED {n:?} {} by marking {}", f.name, p.fns[g].name); }
                    }
                    for (mode, c) in [("release", b.source.clone()), ("checked", emit_library_bundle(&q, Mode::Checked, &modules, Target::Portable).unwrap().source)] {
                        let want = sites.iter().flatten().filter(|&&x| x == g).count();
                        let have = c.matches(&format!("mk_fn{g}(")).count();
                        if have < want + 2 { println!("CALLS {mode} {n:?} {} want {want} have {}", p.fns[g].name, have as i64 - 2); }
                    }
                }
            }
            println!("programs {programs} marked {marks} refused {refused}: inline definitions that reach the marked function: kept {absorbed}, left out {left_out}; others changed {changed}");
            for (n, f, g) in absorbing.iter().take(5) { println!("  kept: {n:?} {f} reaches fn {g}"); }
        }
        "interp" => {
            let p = load(&a[1], false);
            let i = p.fns.iter().position(|f| f.name.name == a[2]).unwrap();
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).unwrap();
            let f = &p.fns[i];
            let inputs: Vec<_> = text.lines().map(|l| {
                let v = l.split_whitespace().zip(&f.params).map(|(w, q)| match f.locals[q.local.index()].ty {
                    Ty::Int(t) => match w.parse::<i128>() { Ok(n) => Value::Int(n, t), Err(_) => Value::Big(Box::new(w.parse::<num_bigint::BigInt>().unwrap()), t) },
                    _ => panic!(),
                }).collect::<Vec<_>>();
                (v, Vec::new())
            }).collect();
            let runs = Interpreter::new(&p).unwrap().run_function_batch(FnId(i as u32), &inputs).unwrap();
            for r in runs {
                match r.outcome { Outcome::Returned(Value::Int(n, _)) => println!("{n}"),
                    Outcome::Returned(Value::Big(n, _)) => println!("{n}"), o => println!("{o:?}") }
            }
        }
        _ => panic!("usage"),
    }
}
