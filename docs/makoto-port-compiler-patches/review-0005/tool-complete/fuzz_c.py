import json, os, random, re, subprocess, sys, collections
CT=None
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'
sys.path.insert(0,R)
import gen_c
from fuzz_a import front
MAX=2**64-1; E=gen_c.ELEM; TOP={'u8':255,'u32':2**32-1,'u64':MAX}[E]
CT={'u8':'uint8_t','u32':'uint32_t','u64':'uint64_t'}[E]
def scal(r,L): return r.choice([0,0,0,1,1,2,3,L,L,L,max(L-1,0),L+1,L//2,L//2,max(L-2,0),r.randint(0,L+3),r.randint(0,L+3),MAX,MAX-1,MAX-r.randint(0,40),2**63,2**32,2*L,(2**64+L)//2])
def inputs(r,fs,per):
    out=[]
    for f in fs:
        for _ in range(per):
            LX=r.choice([0,1,2,3,4,5,7,8,9,15,16,17,31,33,40,64,65,100,140]); LY=r.choice([LX,LX,LX,r.randint(0,LX+3)]); LO=r.choice([LX,LX+LY,LX+LY,LX+LY+2,max(LX-1,0),r.randint(0,LX+LY+1),0,2*LX+2,3*(LX+LY)])
            hi=r.choice([1,3,10,10,40,TOP])
            x=[r.randint(0,hi) for _ in range(LX)]; y=[r.randint(0,hi) for _ in range(LY)]
            if r.random()<.6: x.sort(); y.sort()
            if r.random()<.3:
                y=(x+[1]*LY)[:LY]
                if y and r.random()<.7: y[r.randrange(LY)]^=1
            o=[r.randint(0,99) for _ in range(LO)]
            if r.random()<.3: o.sort()
            sm=r.random()<.65
            a,b=(r.randint(0,3),r.randint(0,3)) if sm else (scal(r,LX),scal(r,LY))
            m,n=scal(r,r.choice([LX,LX,LO])),scal(r,r.choice([LY,LX,LO]))
            if r.random()<.4: m,n=LX,LY
            c=r.choice([0,1,2,3,5,hi//2,hi,r.randint(0,hi)])
            out.append(f'f{f} {E}s:{",".join(map(str,x))} {E}s:{",".join(map(str,y))} {E}s:{",".join(map(str,o))} us:{a} us:{b} us:{m} us:{n} {E}:{c} us:{scal(r,LX)} us:{scal(r,LX)}')
    return out
def table(fs):
    t='static void call(int id, arg *a, FILE *out) {\n    ST x = { (void *)a[0].b, a[0].n }, y = { (void *)a[1].b, a[1].n }, o = { (void *)a[2].b, a[2].n };\n    uint64_t w = a[8].v, t = a[9].v, r = 0;\n    switch (id) {\n'
    for f in fs: t+=f'    case {f}: r = makoto_2rv_4main_f{f}(&x, &y, &o, a[3].v, a[4].v, a[5].v, a[6].v, (ET)a[7].v, &w, &t); break;\n'
    return t+'''    }
    static char buf[1 << 17]; size_t at = 0; for (size_t i = 0; i < a[2].n; i++) at += snprintf(buf + at, sizeof buf - at, i ? ",%llu" : "%llu", (unsigned long long)o.data[i]);
    buf[at < sizeof buf ? at : sizeof buf - 1] = 0;
    fprintf(out, "R %llu %s %llu %llu\\n", (unsigned long long)r, buf, (unsigned long long)w, (unsigned long long)t);\n}\n'''
def bodies(c):
    body={int(m.group(1)):m.group(0) for m in re.finditer(r'\n(?:static[^\n]*) mk_fn(\d+)\([^\n]*\{\n.*?\n\}',c,re.S)}
    wrap={int(a):int(b) for a,b in re.findall(r'makoto_2rv_4main_f(\d+)\([^\n]*\{\n    return mk_fn(\d+)\(',c)}
    return {f:re.sub(r'mk_fn\d+','',body[wrap[f]]) for f in wrap}
def run(seed,count,per,prof,outdir,stats,sanitize):
    d=f'{outdir}/s{seed}_{prof}'; os.makedirs(d,exist_ok=True)
    opt,base=f'{R}/target-drv-{os.environ.get("OPTDRV","opt")}/debug/drv',f'{R}/target-drv-base/debug/drv'
    src,dropped=front(opt,prof,gen_c.module(seed,count,prof),f'{d}/x.mkt')
    subprocess.run([base,'emit',prof,'release',f'{d}/x_base',f'{d}/x.mkt'],check=True)
    fs=sorted(int(x) for x in re.findall(r'pub fn f(\d+)\(',src))
    r=random.Random(seed^0xc0de); lines=inputs(r,fs,per)
    open(f'{d}/in.txt','w').write('\n'.join(lines)+'\n'); open(f'{d}/table.inc','w').write(table(fs))
    subprocess.run([opt,'interp',prof,f'{d}/x.mkt',f'{d}/in.txt',f'{d}/interp.txt','6000'],check=True)
    I=open(f'{d}/interp.txt').read().splitlines()
    keep=[k for k,x in enumerate(I) if x[0]=='R']; open(f'{d}/in_san.txt','w').write(''.join(lines[k]+'\n' for k in keep))
    ps=[]; vs=[('base',[]),('opt',[])]+([('san',['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all','-DSAN'])] if sanitize else [])
    hdr=open(f'{d}/x_opt.h').read()
    for v,fl in vs:
        lib='opt' if v=='san' else v
        ps.append(subprocess.Popen(['clang','-std=c11','-O2','-fwrapv','-fno-strict-aliasing','-Wall','-Wextra','-Werror']+fl+['-DTLIMIT=1500','-DLIBH="x_opt.h"','-DSLICE8=makoto_2rv_slice_'+CT,'-DSLICE32=makoto_2rv_slice_'+CT,'-DST=slice8','-DET='+CT,'-I',d,f'{R}/harness_e.c',f'{d}/x_{lib}.c','-o',f'{d}/h_{v}'],stderr=open(f'{d}/cc_{v}.log','w')))
    out={}
    for p,(v,_) in zip(ps,vs):
        if p.wait(): print('CC FAIL',d,v,open(f'{d}/cc_{v}.log').read()[:800],flush=True); stats['cc fail']+=1; return
        subprocess.run([f'{d}/h_{v}',f'{d}/'+('in_san.txt' if v=='san' else 'in.txt'),f'{d}/{v}.txt'],stderr=open(f'{d}/run_{v}.log','w'))
        out[v]=open(f'{d}/{v}.txt').read().splitlines()
    B,O=out['base'],out['opt']; S=dict(zip(keep,out.get('san',[])))
    if sanitize and len(S)!=len(keep): print('SAN',d,len(S),len(keep),open(f'{d}/run_san.log').read()[:600],flush=True); stats['san fail']+=1
    if not len(I)==len(B)==len(O)==len(lines): print('LEN',d,len(lines),len(I),len(B),len(O),flush=True); stats['len']+=1
    bo,bb=bodies(open(f'{d}/x_opt.c').read()),bodies(open(f'{d}/x_base.c').read())
    ch={f for f in fs if bo[f]!=bb[f]}
    fsrc={int(m.group(1)):m.group(0) for m in re.finditer(r'pub fn f(\d+)\(.*?\n\}\n',src,re.S)}
    kind=lambda f:'search' if 'let mut lo' in fsrc[f] else 'merge' if 'let ie' in fsrc[f] else 'filter' if 'let mut lim' in fsrc[f] else 'plain'
    stats['functions']+=len(fs); stats['dropped']+=dropped; stats['changed']+=len(ch); stats['inputs']+=len(lines)
    for f in fs: stats[f'fn {kind(f)}']+=1; stats[f'changed {kind(f)}']+=f in ch
    bad=collections.OrderedDict()
    for k,l in enumerate(lines):
        if k>=min(len(B),len(O)): break
        f=int(l.split()[0][1:]); i,b,o=I[k],B[k],O[k]
        if f in ch: stats['inputs on changed']+=1
        if i[0]=='R':
            stats['interp returned']+=1; stats['returned on changed']+=f in ch
            if o!=i and 'T' not in (b,o): bad.setdefault(f,[]).append((k,'interp',i,b,o))
            elif b!=i and b!='T': stats['BASE differs from interp']+=1
        else: stats['interp '+i[:9]]+=1
        if b!=o and 'T' not in (b,o): bad.setdefault(f,[]).append((k,'base-vs-opt',i,b,o))
        elif b!=o: stats['timeout differs']+=1
        elif b=='T': stats['both timeout']+=1
        if k in S:
            stats['sanitized inputs']+=1
            if S[k]!=o and 'T' not in (S[k],o): bad.setdefault(f,[]).append((k,'san',i,S[k],o))
    for f,xs in bad.items():
        stats['BAD functions']+=1; kinds=collections.Counter(x[1]+(' (interp fault)' if x[2][0]!='R' else '') for x in xs)
        open(f'{outdir}/bad.txt','a').write(f'==== {d} f{f} {dict(kinds)}\n{fsrc[f]}\n'+'\n'.join(f'{lines[x[0]]}\n   {x[1:]}' for x in xs[:4])+'\n')
        print('BAD',d,f'f{f}',dict(kinds),flush=True)
    for x in ('h_base','h_opt','h_san'):
        if os.path.exists(f'{d}/{x}'): os.remove(f'{d}/{x}')
if __name__=='__main__':
    out=sys.argv[1]; s0,s1=int(sys.argv[2]),int(sys.argv[3]); prof=sys.argv[4]; count,per=int(sys.argv[5]),int(sys.argv[6])
    os.makedirs(out,exist_ok=True); st=collections.Counter()
    for s in range(s0,s1):
        run(s,count,per,prof,out,st,'san' in sys.argv); json.dump(st,open(f'{out}/stats_{prof}_{s0}.json','w'),indent=1)
    print(json.dumps(st,indent=1))
