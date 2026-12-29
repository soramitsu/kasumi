fn probe_wide_and_cleared() {
    let source = r#"
fn rank(x: u128, y: u128) -> u8 { if x < y { 0 } else if x == y { 1 } else { 2 } }
pub fn wide(a: u128, b: u128, c: u128, d: u128) -> u8 { if a == c { rank(b, d) } else { rank(a, c) } }
fn word(x: u64, y: u64) -> u8 { if x < y { 0 } else if x == y { 1 } else { 2 } }
#[clear_registers]
pub fn cleared(a: u64, b: u64, c: u64, d: u64) -> u8 { if a == c { word(b, d) } else { word(a, c) } }
#[clear_registers]
pub fn plain(a: u64, b: u64) -> u64 { a ^ b }
fn main() {}
"#;
    let p = makoto_front::check_linked_package_as(makoto_front::LanguageProfile::V0_2, &[("src/main.mkt", source.as_bytes())],
        &makoto_front::Options { package: "cgen-tests".into(), granted: None }, &[]).unwrap_or_else(|d| panic!("{d:?}")).program;
    let library = emit_library_bundle(&p, Mode::Release, &["main".into()].into(), Target::Portable).unwrap();
    for (k, v) in &library.rust_inline { println!("## {k}\n{v}"); }
}
