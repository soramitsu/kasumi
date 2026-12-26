"""Cursor arithmetic at the edges of the third patch: counters that fall, or advance by other amounts, starts that wrap past 2^64, exact limits
that end after 0, 1, 2 or n iterations, subscripts that wrap back into range. Same signature as gen_n."""
import random,sys
import gen_n
M=2**64-1
def gen(r,name,big):
    pick=r.choice; P=lambda x:r.random()<x; rust=not big or P(.6); L=[]; brk=not rust
    N=pick(['n','m','p.len()','q.len()','n','m']); K=pick(['0usize','a','b','w','1usize',f'{M}usize',f'{M-2}usize','9223372036854775808usize'])
    # the main cursor, possibly shifted by an offset that wraps
    off=pick(['0usize','0usize','a','b',f'{M}usize',f'{M-4}usize','9223372036854775808usize','w'])
    start=f'0usize -% {off}' if off!='0usize' else pick(['0usize','0usize','a','w',f'{N} -% 3']); L.append(f'let mut i = {start};'); idx=f'(i +% {off})' if off!='0usize' else 'i'
    cs=[]
    for c in ('c','d')[:pick([0,1,1,2])]:
        S=pick([M,M,M,1,2,3,7,M-1,M-2,M-6,2**63,2**32]); base=pick([K,'0usize','a','b'])
        L.append(f'let mut {c} = {base} -% ({N} *% {S}usize);'); step=f'{c} = {c} +% {S}usize;' if S<2**62 or P(.4) else f'{c} = {c} -% {M+1-S}usize;'; cs.append((c,S,base,step))
    lim=[f'{idx} < {N}',f'{idx} != {N}',f'{N} -% {idx} != 0',f'{N} > {idx}',f'{idx} < p.len()',f'{idx} < q.len()',f'{idx} +% 1 < {N}',f'{idx} +% 1 != {N}',f'{idx} +% 2 != {N}',f'i != {N} -% {off}',f'i < {N} -% {off}',f'{idx} <= {N}']
    for c,S,base,_ in cs: lim+=[f'{c} != {base}']*3+[f'{c} -% {base} != 0',f'{c} +% {S}usize != {base}',f'{c} < {base}',f'{c} > {base}',f'{base} -% {c} > 0']
    A,B=pick([('p','q')]*5+[('q','p'),('p','s')]); down=[c for c,S,*_ in cs if S==M]
    px,qx=pick([idx]*4+[f'{idx} +% 1',f'{idx} +% a']),pick([idx]*4+[f'{idx} +% 1',f'{idx} +% b'])
    if down and P(.4): base=[b for c,S,b,_ in cs if c==down[0]][0]; px=f'{N} -% ({down[0]} -% {base})'          # a subscript from a falling counter
    if down and P(.3): base=[b for c,S,b,_ in cs if c==down[0]][0]; qx=f'{N} -% ({down[0]} -% {base})'
    X,Y=f'{A}[{px}]',f'{B}[{qx}]'; names=['i']+[c for c,*_ in cs]
    v1,v2=pick([('0','1'),('1','2'),(str(M),'1'),('3','3')]) ; q=r.random(); ret=lambda k:f'return {(v1,v2)[k]};' if q<.6 else f'return {pick(names)};' if q<.85 else f'return i +% {pick(["a","1",str(M)])};'
    pre=[]
    if P(.5): pre=[f'let x = {X};',f'let y = {Y};']; X,Y='x','y'
    f=pick(['ne','ne','ord','ord2','brk']); 
    cmpl={'ne':[f'if {X} != {Y} {{ {ret(0)} }}'],'ord':[f'if {X} < {Y} {{ {ret(0)} }}',f'if {X} > {Y} {{ {ret(1)} }}'],'ord2':[f'if {X} != {Y} {{ if {X} < {Y} {{ {ret(0)} }} {ret(1)} }}'],'brk':[f'if {X} != {Y} {{ {"break;" if brk else ret(0)} }}']}[f]
    steps=[pick(['i = i +% 1;','i = i +% 1;','i += 1;'] if off=='0usize' else ['i = i +% 1;'])]+[s for *_,s in cs]; r.shuffle(steps)
    head=[pick(lim) for _ in range(pick([1,1,2,2,3]))]; body=pre+cmpl+steps
    if P(.3): l=pick(lim); g=f'if !({l}) {{ {pick(["break;",ret(0),ret(1)]) if brk else ret(pick([0,1]))} }}'; body=[g]+body if P(.6) else body+[g]
    if P(.12): body=steps if P(.5) else body; 
    if body==steps: head.append(f'{X} == {Y}' if not pre else f'{A}[{px}] == {B}[{qx}]')
    L+=[f'while {" && ".join(head)} decreases {N} {{']+['    '+x for x in body]+['}','w = i;']
    if cs: L.append('t = (c as% u64);')
    if len(cs)>1: L.append('y = (d as% i64);')
    return f'pub fn {name}{gen_n.SIG} {{\n    '+'\n    '.join(L)+'\n    '+pick(['i','42','i +% k as usize'] if False else ['i','42']+names)+'\n}\n'
def module(seed,count,prof):
    r=random.Random(seed*7919+5); return '\n'.join(gen(r,f'f{1000+k}',prof=='02') for k in range(count))+('fn pad02(x: u128) -> u128 { x }\n' if prof=='02' else '')+'\nfn main() {}\n'
if __name__=='__main__': print(module(int(sys.argv[1]),int(sys.argv[2]),sys.argv[3]))
