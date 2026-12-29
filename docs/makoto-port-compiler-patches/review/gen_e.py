"""Loops around the assumption of the third patch: a completed first iteration compared equal bytes. Limits sit in the head, before, after or
inside the comparison, and a failed one leaves, falls through, sets a flag or skips the comparison. Same signature as gen_n."""
import random,sys,os,re
import gen_n
MODE=gen_n.MODE; HEADS=os.environ.get('HEADS')
def loop(r,u,big,rust,carry):
    """One comparison loop with names ending in u. carry: start from the cursors that an earlier loop left."""
    pick=r.choice; P=lambda x:r.random()<x; i,j,l,z=f'i{u}',f'j{u}',f'l{u}','z'
    two=P(.3); cnt=P(.35); L=[]; brk=not rust
    L.append(f'let mut {i} = '+(carry if carry and P(.7) else pick(['0','0','0','0','0','a','b','w','n -% 1']))+('usize;' if False else ';')); L[-1]=L[-1].replace('= 0;','= 0usize;')
    if two: L.append(f'let mut {j} = {pick(["0usize","a","b",i])};')
    if cnt: L.append(f'let mut {l} = {pick(["n","m","p.len()","q.len()","p.len() -% "+i,"n -% "+i,"0usize"])};')
    J=j if two else i
    limits=[f'{i} < p.len()',f'{i} < p.len()',f'{J} < q.len()',f'{J} < q.len()',f'{i} < m',f'{i} < n',f'{i} != m',f'{i} != n',f'{i} < w',f'a +% {i} < n',f'{i} +% 1 < m',f'{i} +% 1 != p.len()',f'n -% {i} > 0',f'm -% {i} != 0',f'{i} < s.len()',f'{i} <= m',f'{i} -% 1 < n',f'{i} +% 2 != m']
    if cnt: limits+=[f'0 < {l}',f'0 < {l}',f'{l} != 0',f'{l} > 1',f'{l} != 1',f'{l} -% 1 != 0']
    pidx=pick([i]*6+[f'a +% {i}',f'{i} +% 1',f'{i} -% a',f'w +% {i}']+([f'n -% {l}',f'p.len() -% {l}'] if cnt else [])); qidx=pick([J]*6+[f'b +% {J}',f'{J} +% 1',f'{J} -% b']+([f'm -% {l}'] if cnt else []))
    A,B=pick([('p','q')]*6+[('q','p'),('p','s'),('p','p')]); cast=pick(['']*8+[' as i32',' as% i8',' as u16',' as u64'])
    if cast==' as% i8': X,Y=f'({A}[{pidx}] as% i8)',f'({B}[{qidx}] as% i8)'
    else: X,Y=f'{A}[{pidx}]',f'{B}[{qidx}]'
    if cast and cast!=' as% i8': X,Y=f'({X}{cast})',f'({Y}{cast})'
    pre=[]
    if P(.5): pre=[f'let x{u} = {X};',f'let y{u} = {Y};']; X,Y=f'x{u}',f'y{u}'
    if pre and P(.3): pre.reverse()
    sc=pick(['0','1','7']); sc2=pick([sc,'2','18446744073709551615'])
    noise=[f'{z} = {z} +% 1;',f'w = {i};',f't = t +% 3;',f'e = 9;']
    def res(k=0): return pick([sc if k==0 else sc2]*4+([i]*3+[J,f'a +% {i}',f'{i} +% {z}','m','w']))
    posn=P(.4); fixed=pick([i,J,f'a +% {i}',f'{i} +% 1'])
    def ret(k=0): return f'return {fixed};' if posn else f'return {sc if k==0 else sc2};' if P(.75) else f'return {res(k)};'
    out=lambda:pick(['break;',ret(),ret(1)]) if brk else ret(pick([0,1]))
    steps=[pick([f'{i} += 1;',f'{i} = {i} +% 1;'])]+([f'{j} += 1;'] if two else [])+([f'{l} = {l} -% 1;'] if cnt else []); r.shuffle(steps)
    extra=f'let d{u} = s[{pick([i,i,"0",J,f"{i} +% 1"])}];' if P(.12) else (f'let d{u} = (m as BigUint) + 340282366920938463463374607431768211456BigUint;' if big and not rust and P(.12) else '')
    # what an unequal pair does
    def uneq(k=0):
        lim=pick(limits); q=r.random()
        if q<.62: return ret(k)
        if q<.68: return f'if {lim} {{ {ret(0)} }} {ret(1)}'
        if q<.74: return f'if {lim} {{ {ret(k)} }} {pick(noise)}'            # an unequal pair can go on
        if q<.79: return f'if k > 3 {{ {ret(0)} }} {ret(1)}'
        if q<.83: return f'if {pick(["k > 3","w > 2","n < 9","z < 2"])} {{ {ret(k)} }}'
        if q<.90: return f'{pick(noise)} {ret(k)}'
        if q<.95 and brk: return pick(['break;',f'{pick(noise)} break;'])
        return ret(k)
    form=pick(['ne','ne','ne','ord','ord','eqelse','cont','flag','and','or'])
    inner=[pick(limits) for _ in range(pick([0,0,1,1,1,2]))]; head=[pick(limits) for _ in range(pick([1,1,1,2,2,3]))]; r.shuffle(head)
    if form=='ord' and P(.5): cmpl=[f'if {X} < {Y} {{ {uneq(0)} }}',f'if {X} > {Y} {{ {uneq(1)} }}']
    elif form=='ord': cmpl=[f'if {X} != {Y} {{ if {X} < {Y} {{ {uneq(0)} }} {uneq(1)} }}'] if P(.6) else [f'if {X} < {Y} {{ {uneq(0)} }} else {{ if {X} > {Y} {{ {uneq(1)} }} }}']
    elif form=='eqelse': cmpl=[f'if {X} == {Y} {{ }} else {{ {uneq()} }}']
    elif form=='flag': cmpl=[f'let f{u} = {X} == {Y};',f'if !f{u} {{ {uneq()} }}']
    elif form=='and' : cmpl=[f'if {pick(limits)} && {X} != {Y} {{ {uneq()} }}'] if P(.5) else [f'if {X} != {Y} && {pick(limits+["k > 3","w > 2"])} {{ {uneq()} }}']; 
    elif form=='or': cmpl=[f'if !({pick(limits)}) || {X} != {Y} {{ {ret()} }}'] if P(.6) else [f'if {X} != {Y} || !({pick(limits)}) {{ {ret()} }}']
    elif form=='cont' and brk: cmpl=[f'if {X} == {Y} {{ {" ".join(steps)} continue; }}',uneq()+(' '+ret() if P(.5) else '')]
    else: cmpl=[f'if {X} != {Y} {{ {uneq()} }}']
    if form in('and','or') : cmpl=pre+cmpl if P(.4) else [x.replace(f'x{u}',f'{A}[{pidx}]').replace(f'y{u}',f'{B}[{qidx}]') for x in cmpl] if not cast else pre+cmpl
    else: cmpl=pre+cmpl
    if extra: cmpl.insert(r.randrange(len(cmpl)+1) if form!='ord' else 0,extra)
    cont=form=='cont' and brk; body=cmpl if cont else cmpl+steps
    for lim in inner:
        q=r.random()
        if q<.22: body=[f'if !({lim}) {{ {out()} }}']+body
        elif q<.30: body=body[:len(cmpl)]+[f'if !({lim}) {{ {out()} }}']+body[len(cmpl):] if not cont else body
        elif q<.40: body=body+[f'if !({lim}) {{ {out()} }}'] if not cont else body
        elif q<.52: body=[f'if !({lim}) {{ {pick(noise)} }}']+body
        elif q<.58 and not cont: body=body+[f'if !({lim}) {{ {pick(noise)} }}']
        elif q<.72 and not cont: body=[f'if {lim} {{']+['  '+x for x in cmpl]+[pick(['}',f'}} else {{ {pick(noise)} }}',f'}} else {{ {out()} }}'])]+steps
        elif q<.80 and brk: body=[f'if !({lim}) {{ {pick(noise)} {" ".join(steps)} continue; }}']+body
        elif q<.86: body=[f'if !({lim}) {{ {pick(noise)} {ret()} }}']+body
        elif q<.93: head.append(lim)
        else: body=[f'if !({lim}) {{ if k > 3 {{ {ret()} }} }}']+body
    if P(.12) and not two and not cont: head=head+[f'{A}[{pidx}] == {B}[{qidx}]']; body=steps
    dec=l if cnt else 'm'
    if HEADS and P(.5) and not cont and steps:                       # the head moves a cursor
        x=steps[0]; body=[y for y in body if y!=x]; h=pick(head); head=[y for y in head if y!=h]; head.insert(r.randrange(len(head)+1) if P(.4) else 0,f'({{ {x} {h} }})')
    return L,[f'while {" && ".join(head)} decreases {dec} {{']+['    '+x for x in body]+['}'],i,J,(l if cnt else None)
def gen(r,name,big):
    pick=r.choice; P=lambda x:r.random()<x; rust=not big or P(.35); out=['let mut z = 0usize;']
    place=pick(['one']*5+['two','two','outer','outer','if','match','label']) if big or P(.5) else 'one'
    if rust and place in('label','match'): place='one'
    own=big and not rust and P(.25)
    if own and P(.6): out.append('let g8 = (n as BigUint) + 340282366920938463463374607431768211456BigUint;')
    ind=lambda x:['    '+y for y in x]
    a,b,i,j,l=loop(r,'1',big,rust,None)
    if place=='one': out+=a+b
    elif place=='two':
        c,d,i2,j2,l2=loop(r,'2',big,rust,i); out+=a+b+['t = t +% 5;']*P(.5)+c+d; i,j=i2,j2; l=None
    elif place=='outer':
        keep=P(.4); out+=(a if keep else [])+['let mut o9 = 0usize;','while o9 < 3 decreases 3 - o9 {']+ind([] if keep else a)+ind(b)+ind([f'w = {i};','z = z +% 7;'][:pick([0,1,2])]+['o9 += 1;'])+['}']
        if not keep: i=j='z'; l=None
    elif place=='if': out+=a+['if n != 5 {']+ind(b)+['}'+(' else { z = 4; }' if P(.5) else '')]
    elif place=='match': c,d,*_=loop(r,'2',big,rust,None); out+=a+c+['match k {','    0 => {']+ind(b)+['    }','    1 => { z = 8; }','    _ => {']+ind(d)+['    }','}']
    else:
        b=[re.sub(r'return [^;]*;',lambda m:pick([m.group(0),"{ o9 += 1; continue 'top; }","{ z = 6; break 'top; }"]),x,count=1) for x in b]
        out+=['let mut o9 = 0usize;',"'top: while o9 < 3 decreases 3 - o9 {"]+ind(a+b)+['    o9 += 1;','}']; i=j='z'; l=None
    if P(.85): out+=[f'w = {i};',f't = ({j} as% u64) +% t;']
    if l: out.append(f'v = ({l} as% u32);')
    if own:
        if P(.5): out.append('let g9 = (m as BigUint) + 340282366920938463463374607431768211456BigUint; if g9 == 7BigUint { return 77; }')
        if 'g8' in out[1]: out.append('if g8 == 7BigUint { return 78; }')
    return f'pub fn {name}{gen_n.SIG} {{\n    '+'\n    '.join(x for x in out if x)+'\n    '+pick([f'{i} +% z','42','z'])+'\n}\n'
def module(seed,count,prof):
    r=random.Random(seed*6151+(MODE=='c')); big=prof=='02'; out=[gen_n.HELP if MODE=='c' and big else '']
    for k in range(count):
        t=gen(r,f'f{1000+k}',big)
        while not big and ('break' in t or 'continue' in t or 'BigUint' in t): t=gen(r,f'f{1000+k}',big)
        out.append(t)
    if big: out.append('fn pad02(x: u128) -> u128 { x }\n')
    return '\n'.join(out)+'\nfn main() {}\n'
if __name__=='__main__': print(module(int(sys.argv[1]),int(sys.argv[2]),sys.argv[3]))
