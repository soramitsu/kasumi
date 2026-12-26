// Review driver: front end -> library bundle, or front end -> interpreter. No proofs.
use makoto_core::*;
use makoto_interp::{Interpreter, Limits, Outcome, Value};
use std::collections::BTreeMap;
use std::fmt::Write as _;

fn program(profile: &str, path: &str) -> Program {
    let source = std::fs::read(path).unwrap();
    let profile = if profile == "01" { makoto_front::LanguageProfile::V0_1 } else { makoto_front::LanguageProfile::V0_2 };
    match makoto_front::check_linked_package_as(
        profile,
        &[("src/main.mkt", source.as_slice())],
        &makoto_front::Options { package: "rv".into(), granted: None },
        &[],
    ) {
        Ok(p) => p.program,
        Err(d) => {
            eprintln!("FRONT {path}: {d:?}");
            std::process::exit(3)
        }
    }
}

fn arg(text: &str) -> Value {
    let (kind, v) = text.split_once(':').unwrap();
    let ty = |k: &str| match k {
        "u8" => IntTy::U8, "u16" => IntTy::U16, "u32" => IntTy::U32, "u64" => IntTy::U64, "us" => IntTy::Usize,
        "i32" => IntTy::I32, "i64" => IntTy::I64, _ => panic!("{k}"),
    };
    if let Some(k) = kind.strip_suffix('s').filter(|k| *k != "u") {
        let t = ty(k);
        return Value::Array(v.split(',').filter(|x| !x.is_empty()).map(|x| Value::int(x.parse().unwrap(), t)).collect());
    }
    if kind == "bool" { return Value::Bool(v == "1"); }
    Value::int(v.parse().unwrap(), ty(kind))
}

fn show(v: &Value, out: &mut String) {
    match v {
        Value::Int(n, _) => write!(out, "{n}").unwrap(),
        Value::Bool(b) => write!(out, "{}", u8::from(*b)).unwrap(),
        Value::Array(a) => for (i, x) in a.iter().enumerate() { if i > 0 { out.push(','); } show(x, out); },
        Value::Unit => out.push('u'),
        other => write!(out, "{other:?}").unwrap(),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a[1].as_str() {
        "emit" => {
            let p = program(&a[2], &a[5]);
            let mode = if a[3] == "release" { makoto_cgen::Mode::Release } else { makoto_cgen::Mode::Checked };
            let b = match makoto_cgen::emit_library_bundle(&p, mode, &["main".to_string()].into(), makoto_cgen::target::Target::Portable) {
                Ok(b) => b,
                Err(d) => { eprintln!("EMIT {}: {d:?}", a[5]); std::process::exit(4) }
            };
            std::fs::write(format!("{}.c", a[4]), b.source).unwrap();
            std::fs::write(format!("{}.h", a[4]), b.header).unwrap();
            let mut rs = String::new();
            for (name, text) in &b.rust_inline { writeln!(rs, "//@ {name}\n{text}").unwrap(); }
            std::fs::write(format!("{}.rs", a[4]), rs).unwrap();
        }
        // The unit of a standalone executable, with the index of each function.
        "exe" => {
            let p = program(&a[2], &a[5]);
            let mode = if a[3] == "release" { makoto_cgen::Mode::Release } else { makoto_cgen::Mode::Checked };
            match makoto_cgen::emit_c(&p, mode) {
                Ok(c) => std::fs::write(format!("{}.c", a[4]), c).unwrap(),
                Err(d) => { eprintln!("EMIT {}: {d:?}", a[5]); std::process::exit(4) }
            }
            let mut names = String::new();
            for (i, f) in p.fns.iter().enumerate() { writeln!(names, "{i} {}", f.name.name).unwrap(); }
            std::fs::write(format!("{}.names", a[4]), names).unwrap();
        }
        "core" => {
            let p = program(&a[2], &a[3]);
            for f in &p.fns { if a.get(4).is_none_or(|n| *n == f.name.name) && f.body.is_some() { println!("{:#?}", f.body); } }
        }
        "interp" => {
            let p = program(&a[2], &a[3]);
            let steps: u64 = a.get(6).map_or(200_000, |s| s.parse().unwrap());
            let it = Interpreter::new(&p).unwrap().with_contract_checking(false)
                .with_limits(Limits { max_steps: steps, ..Limits::default() });
            let ids: BTreeMap<&str, FnId> = p.fns.iter().enumerate().map(|(i, f)| (f.name.name.as_str(), FnId(i as u32))).collect();
            let text = std::fs::read_to_string(&a[4]).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
            for (i, l) in lines.iter().enumerate() { groups.entry(l.split_whitespace().next().unwrap()).or_default().push(i); }
            let mut result = vec![String::new(); lines.len()];
            for (f, idx) in groups {
                let inputs: Vec<_> = idx.iter().map(|&i| (lines[i].split_whitespace().skip(1).map(arg).collect::<Vec<_>>(), vec![])).collect();
                let runs = it.run_function_batch(ids[f], &inputs).unwrap();
                for (&i, r) in idx.iter().zip(runs) {
                    let mut s = String::new();
                    match r.outcome {
                        Outcome::Returned(v) => {
                            s.push_str("R ");
                            show(&v, &mut s);
                            for x in r.referents.iter().flatten() { s.push(' '); show(x, &mut s); }
                        }
                        Outcome::Fault(x) => write!(s, "F {}", x.class.name()).unwrap(),
                        Outcome::ResourceLimit(_) => s.push('L'),
                        Outcome::Inconclusive(_) => s.push('I'),
                    }
                    result[i] = s;
                }
            }
            std::fs::write(&a[5], result.join("\n") + "\n").unwrap();
        }
        _ => panic!(),
    }
}
