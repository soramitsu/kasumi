import re
Q='/private/tmp/claude-501/s/929253801893/scratchpad/m57check/mut/crates/kasumi-query/'
p=Q+'src/structured/predicate.rs'; s=open(p).read(); names={}
def r(n,name,a,b,count=1,at=1):
    global s
    assert s.count(a)>=1,(n,a); 
    if count: assert s.count(a)==count,(n,s.count(a))
    parts=s.split(a); s=a.join(parts[:at])+b+a.join(parts[at:]); names[n]=name
r(1,"boolean kinds swapped","(2 + u32::from(*value), &[])","(if m(1) { 3 - u32::from(*value) } else { 2 + u32::from(*value) }, &[])")
r(2,"null treated as missing","(Some(Value::Null), _) => (1, &[])","(Some(Value::Null), _) => (if m(2) { 0 } else { 1 }, &[])")
r(3,"decimal text read as a text","(Some(Value::String(text)), Some(Decimal)) => (4,","(Some(Value::String(text)), Some(Decimal)) => (if m(3) { 5 } else { 4 },")
r(4,"text of a wrong type passes as other","(Some(Value::String(text)), None | Some(String | StringArray)) => (5,","(Some(Value::String(text)), None | Some(String | StringArray)) => (if m(4) && text.is_empty() { 6 } else { 5 },")
r(5,"boolean constants swapped","Some(1 + u64::from(*value))","Some(if m(5) { 2 - u64::from(*value) } else { 1 + u64::from(*value) })")
r(6,"text limit not enforced at its end","if end > TEXTS {","if (if m(6) { start } else { end }) > TEXTS {")
r(7,"exclusive lower bound becomes inclusive","key(low)? + u64::from(from == 2)","key(low)? + u64::from(from == 2 && !m(7))")
r(8,"exclusive upper bound becomes inclusive","key(high)? - u64::from(to == 2)","key(high)? - u64::from(to == 2 && !m(8))")
r(9,"open lower bound of numbers lets other values in","=> (4, u64::MAX),","=> (if m(9) { 3 } else { 4 }, u64::MAX),")
r(10,"open lower bound of booleans admits null","=> (1, 2),","=> (if m(10) { 0 } else { 1 }, 2),")
r(11,"jump loses its checks","exits.map(|edge| edge.at << 16 | edge.owed)","exits.map(|edge| edge.at << 16 | if m(11) { 0 } else { edge.owed })")
r(12,"one check too many for a node","entry.owed += 1;","entry.owed += if m(12) && matches!(node, Scan::Not(_)) { 2 } else { 1 };")
r(13,"no check for an empty filter","Scan::All => hit,","Scan::All => if m(13) { return hit } else { hit },")
r(14,"not without exchange","self.node(child, end, [miss, hit])","self.node(child, end, if m(14) { [hit, miss] } else { [miss, hit] })")
r(15,"empty and is a mismatch",".rfold(hit, |next, child| self.node(child, end, [next, miss]))",".rfold(if m(15) && children.is_empty() { miss } else { hit }, |next, child| self.node(child, end, [next, miss]))")
r(16,"start loses its checks","code.start = entry.at << 32 | entry.owed;","code.start = entry.at << 32 | if m(16) { 1 } else { entry.owed };")
r(17,"checks of a jump at most one","for _ in 0..jump as u32 {","for _ in 0..if m(17) { (jump as u32).min(1) } else { jump as u32 } {")
r(18,"check of the test before the field","let actual = value(leaf.path);","if m(18) && leaf.side != Side::Direct { cancellation.check()?; }\n            let actual = value(leaf.path);")
r(19,"check of the test missing","            } else {\n                cancellation.check()?;","            } else {\n                if !m(18) && !m(19) && !(m(20) && leaf.side == Side::Presence) && !(m(21) && actual.is_none()) { cancellation.check()?; }")
names[20]="check missing for presence"; names[21]="check missing for an absent field"
r(22,"fallback counts a second check","leaf.test.evaluate(actual, kind, &self.quiet)?","leaf.test.evaluate(actual, kind, if m(22) { cancellation } else { &self.quiet })?")
r(23,"fallback always false","let pass = if leaf.side","let pass = if m(23) && leaf.side == Side::Direct { cancellation.check()?; false } else if leaf.side")
r(24,"end of the program read as a match","return Ok(at == loan.count);","return Ok(if m(24) { at >= loan.count } else { at == loan.count });")
r(25,"presence of null fails","(Side::Presence, Some(_)) => (6, &[][..]),","(Side::Presence, Some(value)) => (if m(25) && value.is_null() { 0 } else { 6 }, &[][..]),")
r(26,"no program at all",".filter(Code::gains);\n        #[cfg(test)]\n        let code = tests::selected(code);\n        Self { scan, code }",".filter(|code| !m(26) && code.gains());\n        #[cfg(test)]\n        let code = tests::selected(code);\n        Self { scan, code }")
r(27,"no program for single tests","Code::test(test)).filter(Code::gains);","Code::test(test)).filter(|code| !m(27) && code.gains());")
r(28,"kind ignored for a single test","code.run(kind, cancellation, |_| actual)","code.run(if m(28) { None } else { kind }, cancellation, |_| actual)")
r(29,"program reads the first field for all","let actual = value(leaf.path);","let actual = value(if m(29) { self.leaves[0].path } else { leaf.path });")
r(30,"failed test leaves its words behind","            self.program.truncate(words);\n","            if !m(30) { self.program.truncate(words); }\n")
r(31,"failed test leaves its texts behind","            self.texts.truncate(texts);\n","            if !m(31) { self.texts.truncate(texts); }\n")
r(32,"list middle off by one","[LISTED, start, middle, middle, self.program.len() as u64]","[LISTED, start, if m(32) { middle.saturating_sub(1) } else { middle }, middle, self.program.len() as u64]")
r(33,"document error order: checks after a result dropped","let Some(leaf) = self.leaves.get(at as usize) else {","if m(33) && at >= loan.count { /* as before */ }\n            let Some(leaf) = self.leaves.get(at as usize) else {")
r(34,"library build only: check missing","let loan = Loan {\n            program: self.program","#[cfg(not(test))]\n        let cancellation = if m(34) { &self.quiet } else { cancellation };\n        let loan = Loan {\n            program: self.program")
r(35,"library build only: the first jump makes one check","let mut jump = self.start;","let mut jump = self.start;\n        #[cfg(not(test))]\n        if m(35) { jump = jump >> 32 << 32 | 1; }")
s+='''
unsafe extern "C" { static mut m57_mutant: u32; }
pub(crate) fn m(n: u32) -> bool {
    static MUTANT: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MUTANT.get_or_init(|| {
        let n = std::env::var("M57_MUTANT").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        unsafe { m57_mutant = n };
        n
    }) == n
}
'''
s=s.replace("impl Loan<'_> {","impl Loan<'_> {\n",1)
s=s.replace("fn word(text: &[u8]) -> u64 {","fn word(text: &[u8]) -> u64 {\n    m(0);",1)
s=s.replace("let Self {\n            program,\n            count,\n            texts,\n        } = self;","m(0);\n        let Self {\n            program,\n            count,\n            texts,\n        } = self;",1)
open(p,'w').write(s)
p=Q+'makoto/predicate/predicate.c'; s=open(p).read()
def c(n,name,func,a,b,at=1):
    global s
    i=re.search(r"^static[^;{]*\b"+func+r"\([^;{]*\{",s,re.M).start(); j=s.index("\n}\n",i); body=s[i:j]; assert body.count(a)>=at,(n,a,body.count(a))
    parts=body.split(a); body=a.join(parts[:at])+b+a.join(parts[at:]); s=s[:i]+body+s[j:]; names[n]=name
c(41,"C number: sign byte","mk_fn6","(UINT64_C(45))","(m57_mutant == 41 ? UINT64_C(43) : UINT64_C(45))")
c(42,"C number: 18 bytes","mk_fn6","(UINT64_C(19))","(m57_mutant == 42 ? UINT64_C(18) : UINT64_C(19))")
c(43,"C number: 17 places","mk_fn6","(UINT64_C(16))","(m57_mutant == 43 ? UINT64_C(17) : UINT64_C(16))")
c(44,"C number: 18 digits accepted","mk_fn6","(UINT64_C(100000000000000000))","(m57_mutant == 44 ? UINT64_C(1000000000000000000) : m57_mutant == 46 ? UINT64_C(10000000000000000) : UINT64_C(100000000000000000))"); names[46]="C number: 17 digits refused"
c(45,"C number: colon is a digit","mk_fn6","(UINT64_C(57))","(m57_mutant == 45 ? UINT64_C(58) : UINT64_C(57))")
c(47,"C pack: scale step of 10^13","mk_fn9","(UINT64_C(10000000000000))","(m57_mutant == 47 ? UINT64_C(1000000000000) : UINT64_C(10000000000000))")
c(48,"C pack: last scale step","mk_fn9","(UINT64_C(10000000000000000))","(m57_mutant == 48 ? UINT64_C(1000000000000000) : UINT64_C(10000000000000000))",2)
c(49,"C order: bytes reversed","mk_fn11","order < 0 ?","(m57_mutant == 49 ? order > 0 : order < 0) ?")
c(50,"C order: shorter text equals","mk_fn11","v9 = ((v8) == (v4));","v9 = m57_mutant == 50 ? 1 : ((v8) == (v4));")
c(51,"C step: invalid position accepted","mk_fn7","(uint64_t)(v5) >= (uint64_t)(v1)","(m57_mutant == 51 ? 0 : (uint64_t)(v5) >= (uint64_t)(v1))")
c(52,"C between: upper bound excluded","mk_fn15","v17 = ((uint64_t)(v4) <= (uint64_t)(v13));","v17 = m57_mutant == 52 ? ((uint64_t)(v4) < (uint64_t)(v13)) : ((uint64_t)(v4) <= (uint64_t)(v13));")
c(53,"C between: lower bound excluded","mk_fn15","v15 = ((uint64_t)(v10) <= (uint64_t)(v4));","v15 = m57_mutant == 53 ? ((uint64_t)(v10) < (uint64_t)(v4)) : ((uint64_t)(v10) <= (uint64_t)(v4));")
c(54,"C presence: reversed","mk_fn15","v21 = ((v19) == (v20));","v21 = m57_mutant == 54 ? ((v19) != (v20)) : ((v19) == (v20));")
c(55,"C ordered: included lower text excluded","mk_fn15","v53 = ((v10) == (UINT64_C(1)));","v53 = m57_mutant != 55 && ((v10) == (UINT64_C(1)));")
c(56,"C ordered: excluded upper text included","mk_fn15","v62 = ((v13) == (UINT64_C(1)));","v62 = m57_mutant == 56 || ((v13) == (UINT64_C(1)));")
c(57,"C listed: the last word missed","mk_fn13","v20 = ((uint64_t)(v9) < (uint64_t)(v19));","v20 = ((uint64_t)(v9) + (m57_mutant == 57) < (uint64_t)(v19));")
c(58,"C listed: nearest word instead of an equal one","mk_fn13","v24 = ((v23) == (v3));","v24 = m57_mutant == 58 || ((v23) == (v3));")
c(59,"C same: length only","mk_fn10","{","{\n    if (m57_mutant == 59) return (uint8_t)((*v0).len == v3 - v2);")
c(60,"C named: empty list side","mk_fn14","{","{\n    if (m57_mutant == 60 && v4 - v3 == 1) return 0;")
c(61,"C decide: pass ignored for the last instruction","mk_fn8","{","{\n    if (m57_mutant == 61 && v2 + 1 == v1 && v1 > 200) v3 = 1;")
s=s.replace("#include <stdint.h>","#include <stdint.h>\nuint32_t m57_mutant;",1)
open(p,'w').write(s)
import json; json.dump(names,open('/private/tmp/claude-501/s/929253801893/scratchpad/m57check/mutants.json','w'))
print(len(names))
