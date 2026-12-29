"""Hand-written loops around the new rules, run with the harness of fuzz_n. usage: hand_n.py OUTDIR s0 s1 per"""
import os,sys,re; os.environ['MODE']=os.environ.get('MODE','c')
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; sys.path.insert(0,R)
import gen_n,fuzz_n,collections,json
W='while i < p.len() && i < q.len()'
def L(cond,body,pre='let mut i = 0usize;',after='w = i;\n    i',ret='return i;',cmp='if p[i] != q[i] {{ {ret} }}',step='i += 1;',where='before'):
    c=cmp.format(ret=ret); b=(body+' '+c if where=='before' else c+' '+body)
    return f'{pre}\n    while {cond} decreases m {{ {b} {step} }}\n    {after}'
C='i < p.len() && i < q.len()'
P=[
 # a third sequence of every kind, read before and after the comparison
 *[L(C,f'let z0 = {s}[{ix}];',pre,where=wh,ret=ret) for s,pre in (('s','let mut i = 0usize;'),('z','let mut i = 0usize;'),('ar','let ar = [7u32, 1, 2, 3, 4, 5, 6, 7, 8]; let mut i = 0usize;'),('c1.v','let c1 = Rec { v: copy(&s), f: [1, 2, 3, 4, 5, 6, 7, 8], c: 5 }; let mut i = 0usize;'),('c1.f','let c1 = Rec { v: copy(&s), f: [1, 2, 3, 4, 5, 6, 7, 8], c: 5 }; let mut i = 0usize;'),('vv','let vv = copy(&s); let mut i = 0usize;'))
   for ix,wh,ret in (('i','before','return i;'),('i','after','return 1;'),('i +% a','before','return (z0 as usize);'),('a','after','return i;'))],
 # refinements and aliases
 L(C+' && i < lim','','let mut i = 0usize; let lim: Small = if m < 100 { m } else { 100 };'),
 L(C+' && (i as Idx) < (m as Idx)','','let mut i: Idx = 0;'),
 L('i < q.len() && i < p.len()','let z0: Byte = p[i];','let mut i = 0usize;'),
 # operations that can fault or call
 L(C,'let z0 = len_of(&s[a..]);',),
 L(C,'let z0 = id(i);'),
 L(C,'let z0 = opt(i); match z0 { Some(x) => {} None => { return 5; } }'),
 L(C,'let z0 = (i as BigUint) / (a as BigUint);'),
 L(C,'let z0 = (n as BigUint) % 7BigUint;'),
 L(C,'let z0 = h / -1;'), L(C,'let z0 = h % -1;'), L(C,'let z0 = 0i64 -% h; let z1 = h *% 3; let z2 = !h;'),
 L(C,'let z0 = (h as i128) / (o as i128);'),
 L(C,'let z0 = m << 63; let z1 = g >> 31; let z2 = k << 7;'),
 L(C,'let z0 = (m as BigUint) << (k as u32);'),
 L(C,'let z0 = (m as BigInt) >> 3;'),
 L(C,'let z0 = (n as BigUint) - (m as BigUint);'),
 L(C,'let z0 = n - m;'), L(C,'let z0 = n * m;'), L(C,'let z0 = n + m;'),
 L(C,'let z0 = (n as u32);'), L(C,'let z0 = (h as usize);'), L(C,'let z0 = (h as u128) as usize;'),
 # faults only at the difference
 L(C,'',ret='let z0 = s[i]; return 3;'), L(C,'',ret='let z0 = m / a; return 3;'), L(C,'',ret='let z0 = m >> (b as% u32); return i;'), L(C,'',ret='let z0 = s[i +% 1]; return i;'), L(C,'',ret='let z0 = p[i]; return i;'), L(C,'',ret='let z0 = z[a]; return 0;'), L(C,'let z1 = z[a];',ret='let z0 = z[a]; return 0;'),
 L(C,'',ret='let z0 = len_of(&s[i..]); return z0;'), L(C,'',ret='w = s[i] as usize; return 2;'), L(C,'',ret='t = 5; let z0 = s[i]; return 2;'),
 # cursors of other types
 L('i < p.len() && i < q.len()','','let mut i = a;','i','return 0;',step='i = i +% 1;'),
 L('(i as usize) < p.len() && (i as usize) < q.len()','','let mut i = 0u128;','(i as usize)','return 0;','if p[i as usize] != q[i as usize] {{ {ret} }}'),
 L('(i as usize) < p.len() && (i as usize) < q.len()','','let mut i = 0BigUint;','(i as usize)','return 0;','if p[i as usize] != q[i as usize] {{ {ret} }}'),
 L('i < (p.len() as% i64) && i < (q.len() as% i64)','','let mut i = o;','(i as% usize)','return 0;','if p[i as% usize] != q[i as% usize] {{ {ret} }}'),
 L('(i as% usize) < p.len() && (i as% usize) < q.len()','','let mut i = h;','(i as% usize)','return 0;','if p[i as% usize] != q[i as% usize] {{ {ret} }}',step='i = i +% 1;'),
 L('(i as usize) < p.len() && (i as usize) < q.len()','','let mut i = k;','(i as usize)','return 0;','if p[i as usize] != q[i as usize] {{ {ret} }}',step='i = i +% 1;'),
 L('i < p.len() && i < q.len() && (i as% u32) < g','','let mut i = (g as usize);'),
 # an unsigned value that passes through another type and back
 *[L(f'i < p.len() && i < q.len() && ({e}) < m','') for e in ('((i as% i64) as% usize)','((i as% u32) as usize)','((i as u128) as usize)','((i as BigUint) as usize)','(((i as BigInt) + 1BigInt) as usize) -% 1','(((i as u128) * 2) as% usize) -% i','((i as% i8) as% usize)','(((i as% i64) +% o) as% usize)','(i + a)','((i as u64) as usize)','(((i as u64) +% (a as u64)) as usize)')],
 *[f'let mut i = 0usize;\n    while i < p.len() && i < q.len() decreases m {{ let j2 = {e}; if j2 >= m {{ return 4; }} if p[i] != q[i] {{ return j2; }} i += 1; }}\n    i' for e in ('((i as BigUint) as usize)','((i as% i64) as% usize)','((i as% u32) as usize)','((i as u64) as usize)','i','(((i as BigInt) + (a as BigInt)) as usize)')],
 # references in every position of the sums
 L('i < w && i < p.len() && i < q.len()','',after='t = (i as u64);\n    i'), L('i +% w < p.len() && i < q.len()','',cmp='if p[w +% i] != q[i] {{ {ret} }}',after='i'),
 L('w -% i > 0 && i < q.len()','',cmp='if p[w -% 1] != q[i] {{ {ret} }}',after='i'), L('w *% 2 -% i > 0 && i < q.len()','',cmp='if p[i] != q[i] {{ {ret} }}',ret='return w +% i;',after='i'),
 L('i < (v as usize) && i < q.len()','let z0 = s[w]; let z1 = s[(e as usize) +% i]; let z2 = s[(t as% usize)];',cmp='if p[(v as usize) -% (v as usize) +% i] != q[i] {{ {ret} }}',ret='return (v as usize) +% i;',after='i'),
 L('i != w && i < q.len()','let z0 = s[w -% i +% i];',after='i'), L('i < rl && i < q.len()','let z0 = z[rl];',after='i'), L('rl != i','let z0 = z[rl +% i];',after='i'),
 L('i < w && i < q.len()','if i < w { t = 1; }',after='i'), L('i < w && i < q.len()','',ret='w = 0; return w;',after='i'),
 # reads that alias, repeat or cancel
 L(C,'let z0 = p[i]; let z1 = q[i]; let z2 = p[i];'), L(C,'let z0 = p[i +% 1];'), L(C,'let z0 = q[i -% 1];'), L(C,'let z0 = s[i -% i];'), L(C,'let z0 = s[m -% i];'), L(C,'let z0 = s[i *% 2];'),
 L(C,'let z0 = s[i]; let z1 = s[i +% 1]; let z2 = s[i +% 2]; let z3 = s[0];'), L(C,'let z0 = s[s.len() -% 1];'), L(C,'let z0 = s[s.len()];'), L(C,'let z0 = s[(p[i] as usize)];'), L(C,'let z0 = s[(s[i] as usize)];'), L(C,'let z0 = s[18446744073709551615];'), L(C,'let z0 = ar[9];','let ar = [1u8, 2, 3]; let mut i = 0usize;') if False else L(C,'let z0 = s[9];'),
 # the test of the head reads as well
 'let mut i = 0usize;\n    while i < p.len() && i < q.len() && p[i] == q[i] decreases m { let z0 = s[i]; i += 1; }\n    w = i;\n    i',
 'let mut i = 0usize;\n    while i < p.len() && s[i] >= 0 && i < q.len() decreases m { if p[i] != q[i] { return i; } i += 1; }\n    i',
 'let mut i = 0usize;\n    while i < m && p[i] == q[i] && s[i] == p[i] decreases m { i += 1; }\n    i',
 'let mut i = 0usize; let mut c = n;\n    while c > 0 decreases m { c -= 1; if p[i] != q[i] { return c; } let z0 = s[c]; i += 1; }\n    i',
 'let mut i = 0usize; let mut c = n;\n    while c > 0 decreases m { let z0 = s[n -% c]; if p[n -% c] != q[i] { return z0 as usize; } i += 1; c -= 1; }\n    i',
 'let mut i = 0usize; let mut j = b;\n    while i < p.len() && j < q.len() decreases m { let z0 = s[i +% j]; if p[i] != q[j] { return i; } i += 1; j += 1; }\n    j',
 'let mut i = 0usize; let mut j = b;\n    while i < p.len() && j < q.len() decreases m { let z0 = s[j -% i]; if p[i] != q[j] { return i; } i += 1; j += 1; }\n    j',
 'let mut o2 = 0usize;\n    while o2 < 3 decreases 3 - o2 { let mut i = o2; while i < p.len() && i < q.len() decreases m { let z0 = s[i -% o2]; if p[i] != q[i] { return i +% o2; } i += 1; } o2 += 1; }\n    o2',
]
HELP=gen_n.HELP+'''type Idx = usize;
type Byte = u8;
type Small = usize where self <= 100;
fn len_of(x: &[u8]) -> usize { x.len() }
fn id(x: usize) -> usize { x }
fn opt(x: usize) -> Option<usize> { if x > 40 { None } else { Some(x) } }
'''
def module(seed,count,prof):
    out=[HELP]; 
    for k,b in enumerate(P):
        eff=' uses alloc' if 'copy(' in b else ''; out.append(f'pub fn f{1000+k}{gen_n.SIG}{eff} {{\n    {b}\n}}\n')
    return '\n'.join(out)+'\nfn main() {}\n'
if __name__=='__main__':
    fuzz_n.gen_n.module=module; out=sys.argv[1]; os.makedirs(out,exist_ok=True); st=collections.Counter()
    for s in range(int(sys.argv[2]),int(sys.argv[3])): fuzz_n.run(s,0,int(sys.argv[4]),'02',out,st)
    print(json.dumps(st,indent=1,sort_keys=True))
else: open(R+'/hand/hn.mkt','w').write(module(0,0,'02'))
