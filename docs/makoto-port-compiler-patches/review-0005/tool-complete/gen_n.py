"""Loops around the rules of the second patch: value types in limits and subscripts, extra reads, faulting operations and
references to scalars. MODE=rust uses only what inline Rust accepts, MODE=c adds u32 slices, vectors, structs and &usize.
fn fK(p, q, s: &[u8], a, b, m, n: usize, h, o: i64, g: u32, k: u8, w: &mut usize, t: &mut u64, v: &mut u32, y: &mut i64, e: &mut u8[, z: &[u32], rl: &usize])"""
import random,sys,os,re
MODE=os.environ.get('MODE','rust')
SIGR='(p: &[u8], q: &[u8], s: &[u8], a: usize, b: usize, m: usize, n: usize, h: i64, o: i64, g: u32, k: u8, w: &mut usize, t: &mut u64, v: &mut u32, y: &mut i64, e: &mut u8'
SIG=(SIGR+(', z: &[u32], rl: &usize)' if MODE=='c' else ')'))+' -> usize'
def gen(r,name,big):
    pick=r.choice; P=lambda x:r.random()<x
    ity=pick(['usize']*6+['u64']*2); jty=pick(['usize']*4+['u64']); two=P(.4); cnt=P(.3)
    I='i' if ity=='usize' else '(i as usize)'; J=('j' if jty=='usize' else '(j as usize)') if two else I
    conv=lambda x,ty:x if ty=='usize' else f'({x} as u64)'
    L=[f'let mut i: {ity} = {conv(pick(["0usize","0usize","0usize","a","b"]),ity)};']
    if two: L.append(f'let mut j: {jty} = {conv(pick(["0usize","b","a","b"]),jty)};')
    if cnt: L.append(f'let mut l = {pick(["n","m","p.len()"])};')
    if P(.3): L.append('let tab = [3u8, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8, 9, 7, 9, 3];'); tab='tab'
    else: tab=None
    if P(.12): L.append(f'let lim = ((m as% i64) -% h) as% usize;'); lim='lim'
    else: lim='m'
    base=[f'{I} < p.len()',f'{I} < m',f'{I} < n',f'{J} < q.len()',f'm > {I}',f'{I} != m',f'{I} < s.len()',f'{I} < {lim}',f'!({I} >= p.len())',f'a +% {I} < p.len()']
    if cnt: base+=['l > 0','l != 0','0 < l']
    refs=[f'{I} < *w',f'{I} < (*t as% usize)',f'{I} < (*v as usize)',f'{I} < (*e as usize)',f'{I} +% *w < p.len()',f'*w -% {I} > 0',f'*w *% 2 -% {I} > 0',f'*w *% 3 +% (*v as usize) > {I}',f'{I} != *w',f'{I} +% (*e as usize) < m',f'(*t as% usize) +% *w > {I}',f'{I} -% *w < n',f'(*y as% usize) > {I}',f'*w > *w -% m +% {I}',f'{I} +% 3 < *w']
    if MODE=='c': refs+=[f'{I} < rl',f'{I} +% rl < p.len()',f'rl > {J}']
    U=f'({I} as% i64)'
    odd=[f'{U} < (m as% i64)',f'{U} < h',f'{U} +% o < h',f'{U} -% (n as% i64) < 0',f'({U} as% usize) < m',f'(({U} +% o) as% usize) < n',f'(({U} -% o) as% usize) < m',f'{U} != (m as% i64)',
         f'{U} < (n as% i64) -% (b as% i64)',f'({U} -% (b as% i64)) < 5',f'({I} as i128) + (o as i128) < (n as i128)',f'(({I} as i128) - (b as i128)) as% usize < n',f'({I} as u128) + (b as u128) < (n as u128)',f'({I} as u128) * 2 < (m as u128)',f'((({I} as u128) + (a as u128)) as% usize) < n',f'(({I} as u128) << 60) < ((m as u128) << 60)',
         f'({I} as% u32) < g',f'(({I} as% u32) as usize) < m',f'(({I} as% u16) as usize) +% a < m',f'(({I} as% u8) as usize) < n',f'((({I} as% u8) +% k) as usize) < n',f'((({I} as% u32) +% g) as usize) < m',f'({I} as% u8) < k',f'({I} as% u8) != k',f'(({I} as% i8) as% usize) < m',f'(({I} as% i32) as i64) < h',f'(({I} as% i32) as% usize) != n',
         f'{I} / 2 < m',f'{I} >> 1 < m',f'{I} << 1 < m',f'({I} & 255) < m',f'({I} ^ 0) < m',f'({I} | 0) < n',f'{I} % 7 < m',f'{I} < m / 2',f'{I} < m % 9',f'{I} < m >> 1',f'{I} * 1 < n',f'{I} *% 18446744073709551615 != n',f'0 -% {I} != n',f'{I} +% {I} < n',f'2 *% {I} -% {I} < n',f'(g as usize) > {I}',f'(k as usize) > {I}',f'(g as usize) -% {I} > 0',f'(h as% usize) > {I}',f'(h as% usize) -% {I} != 0',f'-%h < {U}' if False else f'(0i64 -% h) < {U}']
    if big: odd+=[f'({I} as BigInt) < (n as BigInt) - (b as BigInt)',f'({I} as BigUint) + (b as BigUint) < (n as BigUint)',f'({I} as BigInt) + (o as BigInt) < (h as BigInt)',f'({I} as BigInt) != (h as BigInt)',f'({I} as BigUint) < (m as BigUint)',f'({U} as BigInt) < (m as BigInt)',f'(n as BigInt) - ({I} as BigInt) > (b as BigInt)',f'({I} as BigUint) < (g as BigUint)',f'({I} as BigUint) * 1BigUint < (n as BigUint)',f'(m as BigUint) > ({I} as BigUint)',f'(p.len() as BigInt) > ({I} as BigInt) + (o as BigInt)',f'(({I} as% u32) as BigUint) < (m as BigUint)']
    conds=[pick(base) for _ in range(pick([1,1,2,2,3]))]
    if P(.3): conds.append(pick(refs))
    if P(.33): conds.append(pick(odd))
    r.shuffle(conds)
    ix=lambda:pick([I,I,I,J,f'a +% {I}',f'{I} -% a',f'{I} +% 1',f'b +% {J}','0','a','b +% 1','m -% 1',f'*w',f'*w +% {I}',f'{I} -% *w',f'(*v as usize) +% {I}',f'(*e as usize)',f'(*t as% usize) +% {J}',f'(k as usize) +% {I}',f'(g as usize) +% {I}',f'(h as% usize) +% {I}',f'({U} +% o) as% usize',f'(({I} as% u8) as usize)',f'(({I} as% u32) as usize)',f'{I} *% 2',f'm -% {I}',f'{I} / 2',f'{I} % 16',f'{I} & 15']+(['n -% l','l','l -% 1','p.len() -% l'] if cnt else [])+(['*rl' if False else 'rl',f'rl +% {I}'] if MODE=='c' else []))
    src=lambda:pick(['s','s','s','s','p','q']+([tab]*2 if tab else [])+(['z','z','c1.v','c1.f'] if MODE=='c' else []))
    if MODE=='c': L.append(pick(['let c1 = Rec { v: copy(&s), f: [1, 2, 3, 4, 5, 6, 7, 8], c: 5 };'])) if False else None
    c1=False
    def read(x):
        nonlocal c1
        S=src()
        if S.startswith('c1'): c1=True
        return f'let {x} = {S}[{ix()}];'
    flt=lambda x:f'let {x} = '+pick(['m / a','m % b','n / 3','n % 7','m / *w','m % (k as usize)','m << (k as% u32)' if False else 'm >> ((b & 63) as% u32)','m >> 3','m << 5','h / o','h % o','h / 3','h / -1','h % -1','o % 5','g / 3','g % (*v)','(*e) / k','(k / 2) % 5','m >> (a as% u32)','g << 2','g >> (*v)','(m as u128) / (n as u128)','(m as i128) % (o as i128)','0i64 -% h','!m','m &  n','(m as% u8) / 7','g >> 31','k >> 7','k << 7','h >> 63','h << 1']+(['(m as BigUint) / (a as BigUint)','(m as BigInt) / 3BigInt','(m as BigUint) + (n as BigUint)','(h as BigInt) % (o as BigInt)'] if big else []))+';'
    pidx=pick([I]*5+[f'a +% {I}',f'{I} -% a',f'*w +% {I}',f'(k as usize) +% {I}',f'(*v as usize) +% {I}']+(['n -% l'] if cnt else [])+[f'(({U} +% o) as% usize)',f'(({I} as% u32) as usize)'][:1 if P(.5) else 2 if P(.2) else 0]); qidx=pick([J]*5+[f'b +% {J}',f'{J} -% b',f'(*e as usize) +% {J}'])
    A=pick(['p','p','p','s']); B=pick(['q','q','q','p'])
    cast=pick(['']*5+[' as u32',' as i32',' as u16',' as% i8',' as i64',' as u128']+([' as BigUint',' as BigInt'] if big and P(.3) else []))
    X,Y='xa','yb'; cmpv=[f'let xa = {A}[{pidx}]{cast};',f'let yb = {B}[{qidx}]{cast};']
    if P(.3): cmpv.reverse()
    extra=[]; nm=0
    for _ in range(pick([0,0,1,1,1,2,3])): extra.append(read(f'z{nm}')); nm+=1
    if P(.25): extra.append(flt(f'd{nm}')); nm+=1
    zs=[x.split()[1] for x in extra if x.startswith('let z')]
    def result():
        c=[ '0','1','7',I,J,f'a +% {I}',f'{I} +% *w',f'(*v as usize) +% {I}',f'(({I} as% u32) as usize)',f'(({U} +% o) as% usize)','m','*w']+([f'({pick(zs)} as usize)']*3 if zs else [])+(['l'] if cnt else [])
        return pick(c)
    same=P(.35); C=[pick(['0','1','5']),pick(['0','2','18446744073709551615'])]
    def leave(w):
        pre=''
        u=r.random()
        if u<.12: pre=read('q9')+' '
        elif u<.22: pre=flt('q8')+' '
        elif u<.3: pre=pick([f'*w = {I}; ','*t = *t +% 1; ','*y = 0i64 -% *y; '])
        elif u<.36: return pre+pick([f'if {pick(zs)} > 3 {{ return 9; }} ' if zs else '','if a > 3 { return 8; } '])+f'return {result()};'
        return pre+(f'return {C[w]};' if same else f'return {result()};')
    form=pick(['ne','ne','ne','lt','lt','elseeq','brk'])
    step=[pick(['i += 1;','i += 1;','i = i +% 1;'])]
    if two: step.append(pick(['j += 1;','j += 1;','j += 1;','j = j +% 1;']))
    if cnt: step.append(pick(['l -= 1;','l = l -% 1;']))
    r.shuffle(step)
    if form=='ne': test=[f'if {X} != {Y} {{ {leave(0)} }}']
    elif form=='lt': test=[f'if {X} < {Y} {{ {leave(0)} }}',f'if {X} > {Y} {{ {leave(1)} }}']
    elif form=='elseeq': test=[f'if {X} == {Y} {{ }} else {{ {leave(0)} }}']
    else: test=[f'if {X} != {Y} {{ {pick(["break;" if big else "return 3;","*t = 9; "+("break;" if big else "return 3;")])} }}']
    pos=r.random(); k1=r.randrange(len(extra)+1)
    if pos<.45: body=extra+cmpv+test
    elif pos<.75: body=cmpv+test+extra
    elif pos<.9: body=cmpv+extra+test
    else: body=extra[:k1]+cmpv+test+extra[k1:]
    cut=pos>=.45 and pos<.75 or pos>=.9
    if cut: body=[x if not (zs and x.startswith('if')) else x for x in body]
    if P(.25) and body[-1:] and not two: body=body+step
    elif P(.12): body=body[:len(cmpv)]+step+body[len(cmpv):] if pos>=.45 else body+step        # cursors move before later statements
    else: body=body+step
    if c1: L.append('let c1 = Rec { v: copy(&s), f: [1, 2, 3, 4, 5, 6, 7, 8], c: 5 };')
    after=[]
    if P(.8): after+=[f'*w = {I};',f'*t = ({J} as% u64) +% *t;']
    if cnt: after.append('*v = (l as% u32);')
    dec='l' if cnt else 'm'
    eff=' uses alloc' if c1 else ''
    return f'pub fn {name}{SIG}{eff} {{\n    '+'\n    '.join(L+[f'while {" && ".join(conds)} decreases {dec} {{']+['    '+x for x in body]+['}']+after+[pick([I,'42',f'{I} +% {J}'])])+'\n}\n'
HELP='''struct Rec { v: Vec<u8>, f: [u8; 8], c: usize }
fn copy(p: &[u8]) -> Vec<u8> uses alloc {
    let mut v: Vec<u8> = vec_new();
    let ok = vec_try_reserve(&mut v, p.len() + 1);
    if !ok { return v; }
    let mut i = 0usize;
    while i < p.len() decreases p.len() - i { vec_push(&mut v, p[i]); i += 1; }
    v
}
'''
def module(seed,count,prof):
    r=random.Random(seed*7919+(MODE=='c')); big=prof=='02'; out=[HELP if MODE=='c' and big else '']
    for k in range(count):
        t=gen(r,f'f{1000+k}',big)
        while not big and ('u128' in t or 'i128' in t or 'break' in t): t=gen(r,f'f{1000+k}',big)
        t=re.sub(r'\*(w|t|v|y|e)\b',r'\1',t)
        out.append(t)
    if big: out.append('fn pad02(x: u128) -> u128 { x }\n')
    return '\n'.join(out)+'\nfn main() {}\n'
if __name__=='__main__': print(module(int(sys.argv[1]),int(sys.argv[2]),sys.argv[3]))
