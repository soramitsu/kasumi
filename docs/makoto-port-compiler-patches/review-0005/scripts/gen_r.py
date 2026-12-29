"""Programs for the review of 0005: loops that compare two byte ranges, and near misses of them.
Every function: fK(p, q, s: &[u8], a, b, m, n: usize, w: &mut usize, t: &mut u32) -> RET.
module(seed, count) returns (source, {name: {ret, kind, skip}}); skip is True/False if the recognizer must (not) take it, None if either."""
import random,os
READS=float(os.environ.get('READS','.25'))
SIG='(p: &[u8], q: &[u8], s: &[u8], a: usize, b: usize, m: usize, n: usize, w: &mut usize, t: &mut u32)'
CONST={'usize':['0','1','2','7','18446744073709551615'],'u8':['0','1','2','255','128'],'bool':['true','false'],'i32':['0','1','-1','-7','2147483647'],'u32':['0','1','4294967295'],'u64':['0','3','18446744073709551615'],'i64':['0','-1','1','-9000000000']}
def positive(r):
    """A loop inside the recognizer's rules by construction."""
    pick=r.choice; P=lambda x:r.random()<x; L=[]; ret=pick(['usize']*4+['u8','bool','i32','u32','u64','i64'])
    A,B=pick([('p','q')]*4+[('q','p')]+[('p','p')]*4+[('p','s'),('p','tab')])
    if B=='tab': L.append('let tab = [%s];'%', '.join(['0u8']+[str(r.choice([0,0,0,1,127,128,255])) for _ in range(r.choice([3,7,15,16,20]))]))
    cur=pick(['one']*4+['two','two','left','fromleft']); steps=[]; limits=[]; plus=pick(['+%','+%','+%','+'])
    if cur=='one':
        L.append(f'let mut i = {pick(["0usize"]*5+["a","w"])};'); steps=[pick(['i += 1;','i = i +% 1;'])]; X=pick([f'a {plus} i']*5+['i',f'i {plus} 1','i -% a',f'a {plus} i {plus} 3',f'w +% i']); Y=pick([f'b {plus} i']*5+['i',f'i {plus} 2','i -% b'])
        if A==B and X==Y: Y=f'b {plus} i' if X!=f'b {plus} i' else f'a {plus} i'
        limits=['i < m','i < n','n > i','i != n','m -% i > 0','n -% i != 0','i +% 1 < m','!(i >= n)']
        limits+=[f'{X} < {A}.len()']*2+[f'{Y} < {B}.len()']*2+[f'{Y} != {B}.len()']; pos=['i','a +% i','i +% 1','X']; pos=['i','i','a +% i','i +% 1','n -% i']; dec='m'
    elif cur=='two':
        L+=['let mut x = a;','let mut y = b;',f'let xe = a {plus} m;',f'let ye = b {plus} n;']; steps=['x += 1;','y += 1;']; X,Y='x','y'
        limits=['x < xe','y < ye','xe > x','ye != y','x != xe',f'x < {A}.len()',f'y < {B}.len()',f'{A}.len() -% x > 0']; pos=['x','y','x -% a','x +% y -% x','xe -% x']; dec='m'
    elif cur=='left':
        L+=['let mut x = a;','let mut y = b;',pick(['let mut left = n;','let mut left = m;','let mut left = if m < n { m } else { n };'])]; steps=['x += 1;','y += 1;',pick(['left -= 1;','left = left -% 1;'])]; X,Y='x','y'
        limits=['left > 0','left != 0','0 < left','left > 1',f'x < {A}.len()',f'y < {B}.len()']; pos=['left','x','y','n -% left']; dec='left'
    else:
        L+=['let mut left = n;']; steps=['left = left -% 1;']; X,Y=f'a +% n -% left',f'b +% (n -% left)'; limits=['left > 0','left != 0','left > 1',f'{X} < {A}.len()']; pos=['left','n -% left']; dec='left'
    r.shuffle(steps); k=pick([1,1,2,2,3]); head=[pick(limits) for _ in range(k)]; inner=pick(limits) if P(.2) else None
    cast=pick(['']*5+[' as u32',' as u64',' as i32',' as i16']); ex=lambda S,I:f'({S}[{I}]{cast})' if cast else f'{S}[{I}]'
    x,y=ex(A,X),ex(B,Y); body=[]
    if P(.4): body+=[f'let c1 = {x};',f'let c2 = {y};']; x,y='c1','c2'
    if P(.3): x,y=y,x
    kind=pick(['order']*5+['order1','order2','equal','equal','equal2','position','position','resume','resume2','head'])
    lo,hi=(r.sample(CONST[ret],2)); eff=pick(['w = 5;','t = 9;','w = w +% 1;'])
    if kind=='position' and ret!='usize': kind='order'
    if kind=='order': body+=[f'if {x} < {y} {{ return {lo}; }}',f'if {x} > {y} {{ return {hi}; }}']
    elif kind=='order1': body+=[f'if {x} != {y} {{ if {x} < {y} {{ return {lo}; }} return {hi}; }}']
    elif kind=='order2': body+=[f'if {x} >= {y} {{ if {x} != {y} {{ return {lo}; }} }} else {{ return {hi}; }}']
    elif kind=='equal': body+=[f'if {x} != {y} {{ return {lo}; }}']
    elif kind=='equal2': body+=[f'if {x} < {y} {{ return {lo}; }}',f'if {y} < {x} {{ return {lo}; }}']
    elif kind=='position': body+=[f'if {x} != {y} {{ return {pick(pos)}; }}']
    elif kind=='resume': body+=[f'if {x} != {y} {{ {eff} return {lo}; }}']
    elif kind=='resume2': body+=[f'if {x} < {y} {{ return {lo}; }}',f'if {y} < {x} {{ {eff} return {hi}; }}']
    elif kind=='head':
        body=[]; x,y=ex(A,X),ex(B,Y); head.append(f'{x} == {y}')
    if inner and kind!='head':
        g=f'if !({inner}) {{ {pick(["break;",f"return {hi};"])} }}'; body=[g]+body if P(.6) else body
    for nz in range(pick([1,1,2,2,3]) if kind!='head' and P(READS) else 0):
        c={'one':'i','two':'x','left':'x','fromleft':'(n -% left)'}[cur]; body.insert(0,f'let z{nz} = {pick(["s","s","p","q"])}[{pick([c,c,f"{c} +% 1","0","a","w",f"m +% {c}"])}];')
    if kind=='head': order_ok=True
    L+=[f'while {" && ".join(head)} decreases {dec} {{']+['    '+v for v in body+steps]+['}']
    c={'one':'i','two':'x','left':'left','fromleft':'left'}[cur]
    if P(.7): L.append(f'w = {c};')
    if ret=='usize': tail=pick([c,f'{c} +% 100','1','w'])
    else: tail=pick(CONST[ret])
    if P(.4) and cur=='one': L+=[f'if i < m {{ return {hi}; }}',f'if i < n {{ return {lo}; }}']
    return L,ret,tail,'pos:'+kind,None
BASE=['let mut i = 0usize;','while i < m && i < n decreases m {','if p[a +% i] < q[b +% i] { return 0; }','if p[a +% i] > q[b +% i] { return 2; }','i += 1;','}']
# name, replacements on BASE. None of these may be skipped.
NEAR=[('an effect in the body',[('i += 1;','i += 1; w = w +% 1;')]),
 ('an effect in the condition',[('while i < m','while ({ w = w +% 1; i < m })')]),
 ('an effect after the comparison',[('i += 1;','t = t +% 1; i += 1;')]),
 ('an effect on the caller before the comparison',[('if p[a +% i] < q','w = i; if p[a +% i] < q')]),
 ('the cursor is a caller value',[('i','w')]),
 ('a data dependent subscript',[('i += 1;','let z = s[p[a +% i] as usize]; i += 1;')]),
 ('a data dependent right stream',[('q[b +% i]','q[p[i] as usize]')]),
 ('a stride of two',[('i += 1;','i += 2;')]),
 ('a stride of zero in one stream',[('q[b +% i]','q[b]')]),
 ('a falling right stream',[('q[b +% i]','q[b -% i]')]),
 ('two falling streams',[('q[b +% i]','q[b -% i]'),('p[a +% i]','p[a -% i]')]),
 ('an exit on a byte',[('i += 1;','if p[a +% i] == 7 { return 9; } i += 1;')]),
 ('an exit on a third stream',[('i += 1;','if p[a +% i] != s[i] { return 9; } i += 1;')]),
 ('an exit on an unrelated flag',[('i += 1;','if t == 3 { return 9; } i += 1;')]),
 ('a carried sum',[('let mut i = 0usize;','let mut c = 0usize; let mut i = 0usize;'),('i += 1;','c = c +% (p[a +% i] as usize); i += 1;'),('END','w = c;')]),
 ('a carried last byte',[('let mut i = 0usize;','let mut c = 0u8; let mut i = 0usize;'),('i += 1;','c = p[a +% i]; i += 1;'),('END','w = c as usize;')]),
 ('a carried product',[('let mut i = 0usize;','let mut c = 1usize; let mut i = 0usize;'),('i += 1;','c = c *% 3; i += 1;'),('END','w = c;')]),
 ('a missing greater exit',[('if p[a +% i] > q[b +% i] { return 2; }','')]),
 ('an exit on equality',[('p[a +% i] < q','p[a +% i] <= q')]),
 ('signed bytes',[('p[a +% i]','(p[a +% i] as% i8)'),('q[b +% i]','(q[b +% i] as% i8)')]),
 ('masked bytes',[('p[a +% i]','(p[a +% i] & 127)'),('q[b +% i]','(q[b +% i] & 127)')]),
 ('big integer limit',[('i < m','(i as BigUint) + (a as BigUint) < (m as BigUint)')]),
 ('big integer difference limit',[('i < m','(i as BigInt) < (m as BigInt) - (a as BigInt)')]),
 ('an inclusive limit alone',[('i < m && i < n','i <= n')]),
 ('no limit',[('i < m && i < n','p[a +% i] == q[b +% i]')]),
 ('a limit that falls',[('let mut i = 0usize;','let mut e = n; let mut i = 0usize;'),('i < n','i < e'),('i += 1;','e = e -% 1; i += 1;')]),
 ('a division in the body',[('i += 1;','let z = m / n; i += 1;')]),
 ('a variable shift in the body',[('i += 1;','let z = m >> ((n % 70) as u32); i += 1;')]),
 ('a doubled read',[('i += 1;','let z = s[2 *% i]; i += 1;')]),
 ('a falling read',[('i += 1;','let z = s[m -% i]; i += 1;')]),
 ('a 32-bit cursor',[('let mut i = 0usize;','let mut i = 0u32;'),('i < m && i < n','i < (m as% u32) && i < (n as% u32)'),('+% i]','+% (i as usize)]')]),
 ('an 8-bit view of the cursor',[('q[b +% i]','q[b +% ((i as% u8) as usize)]')]),
]
def near(r,k):
    name,edits=NEAR[k%len(NEAR)]; text='\n'.join(BASE+['END'])
    for f,t in edits:
        if f=='i' and t=='w':
            import re
            text=re.sub(r'\bi\b','w',text).replace('let mut w = 0usize;',''); continue
        assert f in text,(name,f); text=text.replace(f,t)
    L=text.replace('END','').split('\n'); return [x for x in L if x],'usize','1' if r.random()<.5 else 'w +% 1','near:'+name,False
def module(seed,count):
    r=random.Random(seed*104729+17); out=[]; meta={}
    for k in range(count):
        L,ret,tail,kind,skip=(near(r,k//4+seed*7) if k%4==3 else positive(r)); name=f'f{k}'
        out.append(f'pub fn {name}{SIG} -> {ret} {{\n    '+'\n    '.join(L)+f'\n    {tail}\n}}\n'); meta[name]=dict(ret=ret,kind=kind,skip=skip)
    return '\n'.join(out)+'\nfn main() {}\n',meta
if __name__=='__main__':
    import sys; print(module(int(sys.argv[1]),int(sys.argv[2]))[0])
