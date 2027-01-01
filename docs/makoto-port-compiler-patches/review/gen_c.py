"""Random searches, appends, merges and plain loops for the cursor bounds and per-loop lowering.
fn fK(x: &[u32], y: &[u32], out: &mut [u32], a: usize, b: usize, m: usize, n: usize, c: u32, w: &mut usize, t: &mut usize) -> usize
"""
import os, random, re, sys
ELEM=os.environ.get('ELEM','u32')
def cmpop(r): return r.choice(['<','<','>','<=','>=','==','!='])
def search(r):
    p=r.choice
    lo0=p(['0usize','0usize','a','m','1usize']); hi0=p(['x.len()','m','n','x.len()','m','a +% m','x.len() -% a','x.len() -% 1'])
    mid=p(['lo + (hi - lo) / 2']*7+['(lo +% hi) / 2','lo +% (hi -% lo) / 2','(hi - lo) / 2 + lo','hi -% (hi -% lo) / 2','lo + (hi - lo) / 2 + 1','lo + (hi - lo) / 3','lo +% (n -% lo) / 2'])
    idx=p(['mid','mid','mid','mid + a','a +% mid','mid *% 2','2 *% mid +% 1','mid *% 3 +% a','mid -% 1','mid + 1','mid -% a','mid +% b +% a','a *% 2 +% mid','mid *% 4294967296','b -% mid'])
    A=p(['lo = mid + 1;']*5+['lo = mid +% 1;','lo = mid;','lo += 1;','lo = mid + 2;'])
    B=p(['hi = mid;']*6+['hi = mid -% 1;','hi -= 1;','hi = mid +% 1;','hi = m;','hi = hi;','hi = lo;','hi = idx;'])
    cond=p(['lo < hi']*6+['hi > lo','lo != hi','lo < hi && t < n','lo < hi && x.len() > a','lo +% 1 < hi','!(lo >= hi)'])
    s=[f'let mut lo = {lo0};',f'let mut hi = {hi0};',f'while {cond} decreases hi {{',f'    let mid = {mid};',f'    let idx = {idx};']
    g=p(['x','x','y','out'])
    v=f'{g}[idx]'
    k=r.random()
    if k<.1: s.append(f'    if mid >= {g}.len() {{ return 77; }}')
    if k>.93: s.append('    let z = tick(&mut hi, 0);')
    if .85<k<=.93: s.append('    hi = hi -% 0;')
    if r.random()<.15: s.append(f'    if {v} == c {{ return mid; }}')
    s+= [f'    if {v} {cmpop(r)} c {{ {A} }} else {{ {B} }}']
    if r.random()<.15: s.append(f'    t = {p(["mid","idx","lo"])};')
    s+=['}','w = lo;','t = hi;']
    return s,'lo'
def app(r,k='k',val=None):
    p=r.choice
    idx=p([k]*7+[f'{k} + a',f'a +% {k}',f'{k} +% 1',f'{k} -% 1',f'{k} *% 2',f'b +% {k} +% a',f'{k} -% a'])
    return f'out[{idx}] = {val or "v"};'
def filt(r):
    p=r.choice
    k0=p(['0usize','0usize','a','b','1usize']); i0=p(['0usize','0usize','a','1usize','m'])
    lim=p(['x.len()','m','n','x.len()','if m < x.len() { m } else { x.len() }'])
    head=p(['i < lim']*5+['lim > i','i != lim','i < x.len()','i < lim && k < out.len()','i < lim && k < n','i < lim && i < y.len()','i <= lim'])
    s=[f'let mut i = {i0};',f'let mut k = {k0};',f'let mut lim = {lim};',f'while {head} decreases lim {{']
    ix=p(['i','i','i','i + a','i +% b','i -% k','k'])
    inc=p(['k += 1;']*7+['k = k +% 1;','k += 2;','k += 1; k += 1;','k = k -% 1;','k = i;','t = k; k += 1;','k = 0;'])
    adv=p(['i += 1;']*8+['i = i +% 1;','i += 2;','if c > 3 { i += 1; } else { i += 2; }','if c < 100 { i += 1; }'])
    B=[f'let v = {p(["x","x","y"])}[{ix}];']
    q=r.q; r.q=0; form=p(['if','if','if','ifelse','always','two','nested','early','other']); r.q=q
    A=app(r)
    cmp_=f'v {cmpop(r)} c'
    if form=='if': B.append(f'if {cmp_} {{ {A} {inc} }}')
    elif form=='ifelse': B.append(f'if {cmp_} {{ {A} {inc} }} else {{ {app(r,val=p(["v","c","7"]))} {p(["k += 1;",inc,""])} }}')
    elif form=='always': B+= [A,inc]
    elif form=='two': B+= [f'if {cmp_} {{ {A} {inc} }}',f'if v {cmpop(r)} 3 {{ {app(r)} {p(["k += 1;","","w = k;"])} }}']
    elif form=='nested': B+= [f'if {cmp_} {{ if v {cmpop(r)} 9 {{ {A} {inc} }} else {{ {inc} {app(r)} }} }}']
    elif form=='early': B+= [f'if {cmp_} {{ if k == out.len() {{ return k; }} {A} {inc} }}',f'if v == 5 {{ return i +% 1000; }}']
    elif form=='other': B+= [f'let z = tick(&mut {p(["k","i","lim","w","t"])}, {p(["0","0","1"])});',f'if {cmp_} {{ {A} {inc} }}']
    if r.random()<.2: B.insert(0,p([f'{app(r,val="c")}','lim = lim -% 0;','let mut q = k; q += 1;','if i == n { return k; }','w = w +% 1;','lim = n;']))
    if r.random()<.75: B.append(adv)
    else: B.insert(0,adv)
    s+=['    '+z for z in B]+['}','w = i;','t = k;']
    return s,'k'
def merge(r):
    p=r.choice
    s=[f'let mut i = {p(["0usize","0usize","a"])};',f'let mut j = {p(["0usize","0usize","b"])};',f'let mut k = {p(["0usize","0usize","a","n"])};',
       f'let ie = {p(["x.len()","x.len()","m","a +% m"])};',f'let je = {p(["y.len()","y.len()","n"])};']
    head=p(['i < ie && j < je']*6+['i < x.len() && j < y.len()','j < je && i < ie','i != ie && j != je','i < ie || j < je','i < ie && j < je && k < n','i < ie'])
    s.append(f'while {head} decreases ie {{')
    B=['let v = x[i];','let u = y[j];']
    st=lambda c:p([c]*8+[c.replace('1','2'),'',c+' '+c])
    I,J,K=st('i += 1;'),st('j += 1;'),lambda:st('k += 1;')
    q=r.q; r.q=0; f=p(['merge','inter','inter3','union','diff']); r.q=q
    a1,a2,a3=app(r),app(r,val='u'),app(r)
    if f=='merge': B.append(f'if v {p(["<=","<",">"])} u {{ {a1} {I} }} else {{ {a2} {J} }}'); B.append(K())
    elif f=='inter': B.append(f'if v < u {{ {I} }} else {{ if v > u {{ {J} }} else {{ {a1} {K()} {I} {J} }} }}')
    elif f=='inter3': B+= [f'if v == u {{ {a1} {K()} }}',f'if v <= u {{ {st("i += 1;")} }}',f'if v >= u {{ {st("j += 1;")} }}']
    elif f=='union': B.append(f'if v < u {{ {a1} {K()} {I} }} else {{ if u < v {{ {a2} {K()} {J} }} else {{ {a3} {K()} {I} {J} }} }}')
    elif f=='diff': B+= [f'let lt = v < u;',f'if lt {{ {a1} {K()} }}',f'if v {p(["<=","<","<="])} u {{ {st("i += 1;")} }}',f'if u {p(["<=","<"])} v {{ {st("j += 1;")} }}']
    if r.random()<.12: B.insert(p([0,1,2]),p(['let z = tick(&mut k, 0);','if v == 9 { return k; }' if False else 'if i == n { return k; }','w = k;','let ke = k +% 1;']))
    s+=['    '+z for z in B]+['}','w = i;','t = j;']
    return s,'k'
def plain(r):
    p=r.choice
    q=r.q; r.q=0
    f=p(['sum','count','eqc','eqp','map','fill','scan','min','add2','table','window','down']); r.q=q
    lim=p(['x.len()','m','n','x.len()','if x.len() < y.len() { x.len() } else { y.len() }','if m < x.len() { m } else { x.len() }'])
    i0=p(['0usize','0usize','a','1usize'])
    s=[f'let mut i = {i0};',f'let lim = {lim};','let mut acc = 0usize;']
    hd=p(['i < lim','i < lim','i < x.len()'])
    st=p(['i += 1;','i += 1;','i = i +% 1;'])
    if f=='sum': b=[f'acc = acc +% (x[i] as usize);',st]
    elif f=='count': b=[f'if x[{p(["i","i","i + a"])}] {cmpop(r)} c {{ acc += 1; }}',st]
    elif f=='eqc': b=[f'if x[{p(["i","a + i","i"])}] != y[{p(["i","i + b","i"])}] {{ return {p(["0","1","99","i"])}; }}',st]
    elif f=='eqp': b=[f'if x[i] != y[i] {{ return i; }}',st]
    elif f=='map': b=[f'out[{p(["i","i","i + a"])}] = x[i] {p(["+%","*%","^"])} {p(["c","y[i]","7"])};',st]
    elif f=='fill': b=[f'out[i] = {p(["c","0","9"])};',st]
    elif f=='scan': b=[f'if x[i] {cmpop(r)} c {{ return i; }}',st]
    elif f=='min': s.insert(0,'let mut mi = c;'); b=['if x[i] < mi { mi = x[i]; acc = i; }',st]
    elif f=='add2': b=['if x[i] == c { acc += 1; } else { acc += 2; }',st]
    elif f=='table':
        s.insert(0,'let tb: [u32; 16] = [3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8, 9, 7, 9, 3];'); b=[f'acc = acc +% (tb[(x[i] {p(["%","&"])} {p(["16","15","7"])}) as usize] as usize);',st]
    elif f=='window': hd='lim -% i >= 4'; b=['out[i] = x[i + 3];','acc = acc +% (x[i] as usize);','i += 4;']
    else: s[0]=f'let mut i = {lim};'; hd='i > 0'; b=['i -= 1;','out[i] = x[i];']
    if f=='eqc' and r.random()<.5: s=[z.replace('let lim','let lim') for z in s]
    return s+[f'while {hd} decreases lim {{']+['    '+z for z in b]+['}','w = i;'],'acc'
class Near(random.Random):
    'Prefers the first, canonical option with probability q, so that most programs stay near a recognized shape.'
    q=0
    def choice(self,xs):
        if self.random()<self.q: return xs[0]
        return super().choice(xs)
def gen(r,name,big):
    r.q=0
    q=r.choice([0,.5,.8,.8,.9])
    kind=r.choice([search,filt,filt,merge,plain,plain])
    r.q=q; s,ret=kind(r); r.q=0
    if r.random()<.15:
        o=r.choice(['n','a','3usize'])
        s=['let mut rr = 0usize;','let mut last = 0usize;',f'while rr < 3 && rr < {o} decreases 3 - rr {{']+['    '+z for z in s]+[f'    last = last *% 31 +% {ret};','    rr += 1;','}']; ret='last'
    pre=post=[]
    if big:
        k=r.random()
        if k<.2: pre,post=['let tt = (a, b);'],['if tt.1 == 12345 { return tt.0; }']
        elif k<.35: pre,post=['let bb = (a as u128) *% (b as u128);'],['if bb == 12345 { return 5; }']
        elif k<.5: pre,post=['let gg = (a as BigUint) * (b as BigUint);'],['if gg == 12345BigUint { return 5; }']
        elif k<.6: pre,post=['let mut ee = 0usize;','while ee < 5 decreases 5 - ee { if ee == a { break; } ee += 1; }'],['if ee == 99 { return 1; }']
    return '\n    '.join([f'pub fn {name}(x: &[u32], y: &[u32], out: &mut [u32], a: usize, b: usize, m: usize, n: usize, c: u32, w: &mut usize, t: &mut usize) -> usize {{']+pre+s+post+[ret])+'\n}\n'
HELP='fn tick(u: &mut usize, d: usize) -> usize { u = u +% d; u }\n'
def module(seed,count,prof):
    r=Near(seed); out=[HELP]; big=prof=='02'
    for k in range(count):
        g=gen(r,f'f{k}',big)
        # forward reference parameters by reborrow
        out.append(g)
    if big: out.append('fn pad02(x: u128) -> u128 { x }\n')
    out.append('fn main() {}\n')
    return re.sub(r'\bu32\b',ELEM,'\n'.join(out))
if __name__=='__main__': print(module(int(sys.argv[1]),int(sys.argv[2]),sys.argv[3]))
