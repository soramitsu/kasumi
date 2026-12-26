"""One owner kind, one loop and one placement for each function. The owner lives across the loop's early exit."""
import random,re,sys
BIG='340282366920938463463374607431768211456BigUint'
HELP='''use std::task;
struct Rec { b: BigUint, k: u32 }
struct Mixed { b: BigUint, v: Vec<u8> }
struct Cell { n: u64 }
struct Heavy { v: Vec<u8>, n: u64 }
enum Pay { No, Num(BigUint), Bytes(Vec<u8>) }
#[linear]
struct Token { id: u64 }
#[linear]
struct Held { v: Vec<u8> }
struct Two { a: Shared<BigUint>, b: Shared<BigUint> }
fn seven() -> u64 { 7 }
fn two(n: usize) -> Option<Two> uses alloc {
    let g = shared_try_new(wide(n));
    match g { Some(z) => { let c = shared_clone(&z); Some(Two { a: z, b: c }) } None => None }
}
fn spend(t: Token) -> u64 { let Token { id } = t; id }
fn put(t: Held) -> usize { let Held { v } = t; v.len() }
fn copy(p: &[u8]) -> Vec<u8> uses alloc {
    let mut v: Vec<u8> = vec_new();
    let ok = vec_try_reserve(&mut v, p.len() + 1);
    if !ok { return v; }
    let mut i = 0usize;
    while i < p.len() decreases p.len() - i { vec_push(&mut v, p[i]); i += 1; }
    v
}
fn wide(n: usize) -> BigUint { (n as BigUint) + %s }
''' % BIG
# name: effects, setup, use after the loop, cleanup before a return in the loop (linear values)
OWN={
 'none':('','','',''),
 'biguint':('','let g = wide(n);','if g == 7BigUint { return 91; }',''),
 'bigint':('','let g = (n as BigInt) - 340282366920938463463374607431768211456BigInt;','if g > 0BigInt { return 91; }',''),
 'bigmut':('','let mut g = wide(n); g = g * 3BigUint; g = g + wide(m);','if g == 7BigUint { return 91; }',''),
 'record':('','let g = Rec { b: wide(n), k: 3 };','if g.k == 4 { return 91; }',''),
 'tuple':('','let g = (wide(n), 3u8, wide(m));','if g.1 == 4 { return 91; }',''),
 'option':('','let g = if n == 1 { None } else { Some(wide(n)) };','match g { Some(z) => { if z == 3BigUint { return 91; } } None => {} }',''),
 'array':('','let g = [wide(n), wide(m), 5BigUint];','if g[0] == g[2] { return 91; }',''),
 'enum':('uses alloc','let g = if n > 2 { Pay::Num(wide(n)) } else { Pay::Bytes(copy(&p)) };','match g { Pay::No => { return 91; } Pay::Num(z) => { if z == 3BigUint { return 92; } } Pay::Bytes(v) => { if v.len() == 999 { return 93; } } }',''),
 'vec':('uses alloc','let g = copy(&p);','if g.len() == 999 { return 91; }',''),
 'vecbig':('uses alloc','let mut g: Vec<BigUint> = vec_new(); let ok = vec_try_reserve(&mut g, 2); if !ok { return 90; } vec_push(&mut g, wide(n));','if g.len() == 999 { return 91; }',''),
 'mixed':('uses alloc','let g = Mixed { b: wide(n), v: copy(&p) };','if g.v.len() == 999 { return 91; }',''),
 'box':('uses alloc','let g = box_try_new(wide(n));','match g { Some(z) => { if *z == 3BigUint { return 91; } } None => { return 90; } }',''),
 'shared':('uses alloc','let g = shared_try_new(copy(&p));','match g { Some(z) => { if (*z).len() == 999 { return 91; } } None => { return 90; } }',''),
 'sharedbig':('uses alloc','let g = shared_try_new(wide(n));','match g { Some(z) => { if *z == 3BigUint { return 91; } } None => { return 90; } }',''),
 'sharedtwo':('uses alloc','let g = two(n);','match g { Some(z) => { if *z.a == 3BigUint { return 91; } } None => { return 90; } }',''),
 'mutex':('uses thread, alloc','let g = Mutex::new(Heavy { v: copy(&p), n: 1 });','let k: u64 = g.with_lock(|c: &mut Heavy| c.n); if k == 9 { return 91; }',''),
 'mutexbig':('uses thread','let g = Mutex::new(Rec { b: wide(n), k: 1 });','let k: u32 = g.with_lock(|c: &mut Rec| c.k); if k == 9 { return 91; }',''),
 'atomic':('uses thread','let g = atomic_new(5u64); let b9 = wide(n);','if atomic_load(&g) == 9 { return 91; } if b9 == 3BigUint { return 92; }',''),
 'linear':('uses alloc','let g = Held { v: copy(&p) }; let b9 = wide(n);','let k = put(g); if k == 999 { return 91; } if b9 == 3BigUint { return 92; }','let k9 = put(g); if k9 == 999 { return 95; }'),
 'token':('','let g = Token { id: 4 }; let b9 = wide(n);','let k = spend(g); if k == 9 { return 91; } if b9 == 3BigUint { return 92; }','let k9 = spend(g); if k9 == 9 { return 95; }'),
 'task':('uses thread, alloc','let b9 = wide(n); let g = match task::spawn(move || seven()) { Ok(t) => t, Err(e) => { return 90; } };','let k = task_join(g); if k == 9 { return 91; } if b9 == 3BigUint { return 92; }','let k9 = task_join(g); if k9 == 9 { return 95; }'),
}
def loops(cl):
    r=lambda c:'{ '+cl+f' return {c}; }}'
    return {
 'eqw':['if x.len() == y.len() {','let mut i = 0usize;','while i < x.len() decreases x.len() - i {',f'if x[i] != y[i] {r(0)}','i += 1;','}','}'],
 'eqwoff':['if n < 9 && m < 99 && n + m <= x.len() && m <= y.len() {','let mut i = 0usize;','while i < m decreases m - i {',f'if x[n + i] != y[i] {r(3)}','i += 1;','}','}'],
 'posw':['if x.len() == y.len() {','let mut i = 0usize;','while i < x.len() decreases x.len() - i {',f'if x[i] != y[i] {r("i")}','i += 1;','}','}'],
 'eqb':['let mut i = 0usize;','while i < p.len() && i < q.len() decreases p.len() - i {',f'if p[i] != q[i] {r(0)}','i += 1;','}'],
 'eqb1':['if p.len() == q.len() {','let mut i = 0usize;','while i < p.len() decreases p.len() - i {',f'if p[i] != q[i] {r(5)}','i += 1;','}','}'],
 'posb':['let mut i = 0usize;','while i < p.len() && i < q.len() decreases p.len() - i {',f'if p[i] != q[i] {r("i")}','i += 1;','}'],
 'ordb':['let mut i = 0usize;','while i < p.len() && i < q.len() decreases p.len() - i {',f'if p[i] < q[i] {r(0)}',f'if p[i] > q[i] {r(2)}','i += 1;','}'],
 'scanw':['let mut i = 0usize;','while i < x.len() decreases x.len() - i {',f'if x[i] == 1 {r("i")}','i += 1;','}'],
 'scanb':['let mut i = 0usize;','while i < p.len() decreases p.len() - i {',f'if p[i] == 7 {r("i")}','i += 1;','}'],
 'runb':['let mut i = 0usize;','while i < p.len() decreases p.len() - i {',f'if p[i] != 100 {r("i")}','i += 1;','}'],
 'search':['let mut lo = 0usize; let mut hi = x.len();','while lo < hi decreases hi - lo {','let mid = lo + (hi - lo) / 2;',f'if x[mid] == 1 {r("mid")}','if x[mid] < 1 { lo = mid + 1; } else { hi = mid; }','}'],
 'append':['let mut i = 0usize; let mut k = 0usize;','while i < x.len() decreases x.len() - i {',f'if x[i] == 4 {r("k")}','if k < out.len() { out[k] = x[i]; k += 1; }','i += 1;','}'],
 'sumcount':['let mut i = 0usize; let mut s = 0usize;','while i < x.len() decreases x.len() - i { s = s +% (x[i] as usize); i += 1; }','i = 0; let mut c = 0usize;','while i < p.len() decreases p.len() - i { if p[i] == 7 { c += 1; } i += 1; }',f'if c == 1 {r("s")}'],
}
SIG='(p: &[u8], q: &[u8], x: &[u32], y: &[u32], out: &mut [u32], n: usize, m: usize) -> usize'
import os
PLACES=os.environ.get('PLACES','across,nested,late,twice,param').split(',')
def module(seed,count):
    out=[HELP]; k=0; names=[]; kinds=sorted(OWN); r=random.Random(seed)
    combos=[(o,l,s) for o in kinds for l in loops('') for s in PLACES]
    random.Random(7).shuffle(combos); part=seed%5; size=(len(combos)+4)//5; combos=combos[part*size:(part+1)*size]
    for o,l,s in combos[:count]:
        eff,setup,use,clean=OWN[o]; linear=clean!=''; L=lambda c=clean:loops(c)[l]
        if s=='across': b=[setup]+L()+[use]
        elif s=='nested': b=['if n != 98765 {']+[setup]+L()+[use]+['}']
        elif s=='late': b=[f'let first = wide(m);']+L('')+[setup,use,'if first == 7BigUint { return 80; }']       # declared after the exit
        elif s=='twice': b=['let mut z = 0usize;','while z < 3 decreases 3 - z {',setup]+['if z == 1 {']+L()+['}']+[use,'z += 1;','}']
        elif s=='after': b=L('')+[setup,use]
        elif s=='pair': o2=r.choice(['posb','ordb','eqb','eqb1','posw']); b=['if n != 98765 {']+[setup]+L()+[use]+['}','if m != 98765 {','let h9 = wide(m);']+loops('')[o2]+['if h9 == 7BigUint { return 81; }','}']
        elif s=='arm':
            if o in('mutex','mutexbig','task'): continue
            o2=r.choice(['posb','ordb','eqb','eqb1']); b=['match n {','0 => {','let h9 = wide(m);']+loops('')[o2]+['if h9 == 7BigUint { return 81; }','}','1 => { }','_ => {',setup]+L()+[use,'}','}']
        elif s=='param':
            if o not in ('biguint','bigint','record','tuple','option','array'): continue
            ty={'biguint':'BigUint','bigint':'BigInt','record':'Rec','tuple':'(BigUint, u8, BigUint)','option':'Option<BigUint>','array':'[BigUint; 3]'}[o]
            out.append(f'fn in{k}(p: &[u8], q: &[u8], x: &[u32], y: &[u32], out: &mut [u32], n: usize, m: usize, g: {ty}) -> usize {{\n    '+'\n    '.join(L()+[use,'77'])+'\n}\n')
            b=[setup,f'in{k}(&p, &q, &x, &y, &mut out, n, m, g)']
        while k in (16,32,64,128): k+=1
        if s=='param' and f'fn in{k}(' not in out[-1]: out[-1]=re.sub(r'fn in\d+\(',f'fn in{k}(',out[-1]); b[1]=re.sub(r'in\d+\(',f'in{k}(',b[1])
        out.append(f'// {o} {l} {s}\npub fn f{k}{SIG} {eff} {{\n    '+'\n    '.join(z for z in b if z)+('' if s=='param' else '\n    77')+'\n}\n'); k+=1
    return '\n'.join(out)+'\nfn main() {}\n'
if __name__=='__main__': print(module(int(sys.argv[1]),int(sys.argv[2])))
