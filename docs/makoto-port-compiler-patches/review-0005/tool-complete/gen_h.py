"""Programs in which every function owns heap values around the loops that A, B and C lower."""
import random, re, sys
BIG='340282366920938463463374607431768211456'
HELP='''struct Own { v: Vec<u8>, at: usize }
struct Num { b: BigUint, k: u32 }
enum Msg { No, Data(Vec<u8>, u8) }
fn copy(p: &[u8]) -> Vec<u8> uses alloc {
    let mut v: Vec<u8> = vec_new();
    let ok = vec_try_reserve(&mut v, p.len() + 1);
    if !ok { return v; }
    let mut i = 0usize;
    while i < p.len() decreases p.len() - i { vec_push(&mut v, p[i]); i += 1; }
    v
}
fn wide(n: usize) -> BigUint { (n as BigUint) + %sBigUint }
fn tick(u: &mut usize) -> usize { u = u +%% 1; u }
''' % BIG
SIG='(p: &[u8], q: &[u8], x: &[u32], y: &[u32], out: &mut [u32], n: usize, m: usize) -> usize'
def owners(r):
    pre=[];post=[]
    k=r.sample(['big','big2','bigint','vec','own','tuple','num','box','opt','arr','msg','moved','vecbig'],r.choice([1,1,2,3]))
    if r.random()<.55 and not set(k)&{'big','big2','bigint'}: k.append('big')
    for o in k:
        if o=='big': pre.append('let g = wide(n);'); post.append('if g == 7BigUint { return 91; }')
        if o=='big2': pre+=['let mut g2 = wide(m);','g2 = g2 * 3BigUint;']; post.append('if g2 % 5BigUint == 9BigUint { return 92; }')
        if o=='bigint': pre.append(f'let g3 = (n as BigInt) - {BIG}BigInt;'); post.append('if g3 > 0BigInt { return 93; }')
        if o=='vec': pre.append('let v = copy(&p);'); post.append('if v.len() == 999 { return 94; }')
        if o=='own': pre.append('let o = Own { v: copy(&q), at: n };'); post.append('if o.v.len() == 999 { return o.at; }')
        if o=='tuple': pre.append('let tp = (wide(m), n);'); post.append('if tp.1 == 12345 { return 95; }')
        if o=='num': pre.append('let nu = Num { b: wide(1), k: 3 };'); post.append('if nu.k == 4 { return 96; }')
        if o=='box': pre.append('let bx = box_try_new(n);'); post.append('match bx { Some(z) => { if *z == 12345 { return 97; } } None => { return 98; } }')
        if o=='opt': pre.append('let op: Option<BigUint> = if n > 2 { Some(wide(n)) } else { None };'); post.append('match op { Some(z) => { if z == 3BigUint { return 99; } } None => {} }')
        if o=='arr': pre.append('let ar = [wide(1), wide(2)];'); post.append('if ar[0] == 3BigUint { return 90; }')
        if o=='msg': pre.append('let ms = Msg::Data(copy(&p), 3);'); post.append('match ms { Msg::No => { return 89; } Msg::Data(z, k9) => { if z.len() == 999 { return 88; } } }')
        if o=='moved': pre+=['let mv = copy(&q);','let mw = mv;']; post.append('if mw.len() == 999 { return 87; }')
        if o=='vecbig': pre+=['let mut vb: Vec<BigUint> = vec_new();','let okb = vec_try_reserve(&mut vb, 2);','if okb { vec_push(&mut vb, wide(n)); }']; post.append('if vb.len() == 999 { return 86; }')
    return pre,post,k
def loop(r,k,own):
    P=r.choice; c=P(['0','1','99','18446744073709551615']); d=P(['2','7','0'])
    i=f'i{k}'; L=[]; a=P(['x','x','y']); start=P(['0usize','0usize','n','1usize'])
    f=P(['cmp','cmp','cmp','cmpoff','bytes','bytes','order','pos','sum','count','scan','bscan','map','filter','search','merge','brk','vcmp','table'])
    st=f'{i} += 1;'
    if f in('cmp','cmpoff'):
        o1=o2=i
        if f=='cmpoff': o1=P([i,f'n + {i}',f'{i} + n']); o2=P([i,f'm + {i}'])
        lim=P(['x.len()','m','if x.len() < y.len() { x.len() } else { y.len() }','m'])
        L=[f'let e{k} = {lim};',f'let mut {i} = {start};',f'while {i} < e{k} decreases e{k} {{',f'    if x[{o1}] != y[{o2}] {{ return {P([c,c,c,i,"m"])}; }}','    '+st,'}']
    elif f=='bytes': L=[f'let mut {i} = {start};',f'while {i} < p.len() && {i} < q.len() decreases p.len() {{',f'    if p[{i}] != q[{i}] {{ return {P([c,c,i])}; }}','    '+st,'}']
    elif f=='order': L=[f'let mut {i} = {start};',f'while {i} < p.len() && {i} < q.len() decreases p.len() {{',f'    if p[{i}] < q[{i}] {{ return {c}; }}',f'    if p[{i}] > q[{i}] {{ return {d}; }}','    '+st,'}']
    elif f=='pos': L=[f'let mut {i} = {start};',f'while {i} < m && {i} < p.len() && {i} < q.len() decreases p.len() {{',f'    if p[{i}] != q[{i}] {{ w = {i}; return {i} +% 5; }}','    '+st,'}']
    elif f=='sum': L=[f'let mut {i} = {start};',f'while {i} < {a}.len() decreases {a}.len() {{',f'    acc = acc +% ({a}[{i}] as usize);','    '+st,'}']
    elif f=='count': L=[f'let mut {i} = {start};',f'while {i} < {a}.len() decreases {a}.len() {{',f'    if {a}[{i}] == 1 {{ acc += 1; }}','    '+st,'}']
    elif f=='scan': L=[f'let mut {i} = {start};',f'while {i} < {a}.len() decreases {a}.len() {{',f'    if {a}[{i}] {P([">","==","!="])} 5 {{ return {P([i,c])}; }}','    '+st,'}']
    elif f=='bscan': L=[f'let mut {i} = {start};',f'while {i} < p.len() decreases p.len() {{',f'    if p[{i}] {P(["==","!=","<"])} {P(["1","0","128"])} {{ return {P([i,c])}; }}','    '+st,'}']
    elif f=='map': L=[f'let mut {i} = {start};',f'while {i} < out.len() && {i} < x.len() decreases x.len() {{',f'    out[{i}] = x[{i}] +% 3;','    '+st,'}']
    elif f=='filter': L=[f'let mut {i} = 0usize;',f'let mut k{k} = {P(["0usize","n"])};',f'while {i} < x.len() decreases x.len() {{',f'    let u = x[{i}];',f'    if u {P(["<",">","=="])} 2 {{ if k{k} >= out.len() {{ return {c}; }} out[k{k}] = u; k{k} += 1; }}','    '+st,'}',f'acc = acc +% k{k};']
    elif f=='search': L=['let mut lo%d = 0usize;'%k,'let mut hi%d = x.len();'%k,f'while lo{k} < hi{k} decreases hi{k} {{',f'    let mid = lo{k} + (hi{k} - lo{k}) / 2;',f'    if x[mid] == 1 {{ return {P([c,"mid"])}; }}',f'    if x[mid] < 1 {{ lo{k} = mid + 1; }} else {{ hi{k} = mid; }}','}',f'acc = acc +% lo{k};']
    elif f=='merge': L=[f'let mut {i} = 0usize;',f'let mut j{k} = 0usize;',f'let mut k{k} = 0usize;',f'while {i} < x.len() && j{k} < y.len() decreases x.len() {{',f'    let a1 = x[{i}]; let b1 = y[j{k}];',f'    if a1 < b1 {{ {i} += 1; }} else {{ if a1 > b1 {{ j{k} += 1; }} else {{ if k{k} >= out.len() {{ return {c}; }} out[k{k}] = a1; k{k} += 1; {i} += 1; j{k} += 1; }} }}','}',f'acc = acc +% k{k};']
    elif f=='brk': L=[f'let mut {i} = {start};',f'while {i} < p.len() && {i} < q.len() decreases p.len() {{',f'    if p[{i}] != q[{i}] {{ {P(["break;",f"acc = {i}; break;"])} }}','    '+st,'}',f'acc = acc +% {i};']
    elif f=='vcmp':
        if 'vec' not in own: return loop(r,k,own)
        L=[f'let mut {i} = {start};',f'while {i} < v.len() && {i} < q.len() decreases v.len() {{',f'    if v[{i}] != q[{i}] {{ return {P([c,i])}; }}','    '+st,'}']
    elif f=='table': L=[f'let mut {i} = {start};',f'while {i} < 40 && {i} < p.len() decreases p.len() {{',f'    if p[{i}] != tb[{i}] {{ return {P([c,i])}; }}','    '+st,'}']
    return L+([f'acc = acc +% {i} *% 7;'] if f not in('search',) else [])
def gen(r,name):
    pre,post,own=owners(r); body=[]
    for k in range(r.choice([1,1,2,3])):
        l=loop(r,k,own)
        x=r.random()
        if x<.15: l=[f'if n < {r.choice([3,9])} {{']+['    let inn = wide(3);']+['    '+z for z in l]+[f'    if inn == 7BigUint {{ return 81; }}','}']
        elif x<.28: l=[f'let mut r{k} = 0usize;',f'while r{k} < 2 decreases 2 - r{k} {{']+['    let inw = wide(r%d);'%k,f'    r{k} += 1;']+['    '+z for z in l]+['    if inw == 7BigUint { return 82; }',r.choice(['','    if acc == 13 { continue; }','    if acc > 200 { break; }']),'}']
        elif x<.36: l=[f'let mut r{k} = 0usize;',f'while r{k} < 2 decreases 2 - r{k} {{']+['    let vw = copy(&p);',f'    r{k} += 1;']+['    '+z for z in l]+['    if vw.len() == 999 { return 83; }','}']
        body+=l
    src='\n    '.join(pre+['let mut acc = 0usize;','let mut w = 0usize;']+(['let tb: [u8; 40] = [0; 40];'] if any('tb[' in z for z in body) else [])+body+post+['acc +% w'])
    s=f'pub fn {name}{SIG} uses alloc {{\n    {src}\n}}\n'
    return s
RET='''fn bigpick%d(x: &[u32], y: &[u32], g: BigUint) -> BigUint {
    let h = g + 1BigUint;
    let mut i = 0usize;
    while i < x.len() && i < y.len() decreases x.len() - i { if x[i] != y[i] { return %s; } i += 1; }
    h
}
fn bytepick%d(x: &[u8], y: &[u8], g: BigUint) -> Option<BigUint> {
    let h = g + 1BigUint;
    let mut i = 0usize;
    while i < x.len() && i < y.len() decreases x.len() - i { if x[i] != y[i] { return %s; } i += 1; }
    Some(h)
}
'''
def module(seed,count):
    r=random.Random(seed); out=[HELP]
    vals=['5BigUint','g',BIG+'BigUint','h']; opts=['None','Some(5BigUint)','Some(g)']
    for j in range(3): out.append(RET%(j,r.choice(vals) if j else vals[0],j,opts[j]))
    for k in range(count):
        if k not in (16,32,64,128): out.append(gen(r,f'f{k}'))
    for j in range(3): out.append(f'pub fn f{count+j}{SIG} {{ let z = bigpick{j}(&x, &y, wide(n)); let o = bytepick{j}(&p, &q, wide(m)); let t = match o {{ Some(s) => (s % 1000BigUint) as usize, None => 5 }}; t *% 10000 +% ((z % 1000BigUint) as usize) }}\n')
    return '\n'.join(out)+'\nfn main() {}\n'
if __name__=='__main__': print(module(int(sys.argv[1]),int(sys.argv[2])))
