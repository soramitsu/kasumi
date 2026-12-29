import sys,os,re,subprocess,random,collections,json
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; sys.path.insert(0,R)
import gen_h, fuzz_c
from fuzz_a import front
MAX=2**64-1
def inputs(r,fs,per):
    o=[]
    for f in fs:
        for _ in range(per):
            L=r.choice([0,1,2,5,8,9,15,16,17,31,33,40,41,63,64,65,70,100]); M=r.choice([L,L,L,r.randint(0,L+2)]); hi=r.choice([1,2,9,255])
            p=[r.randint(0,hi) for _ in range(L)]; q=(p+[0]*M)[:M]
            if q and r.random()<.75: q[r.randrange(M)]=r.randint(0,255)
            if r.random()<.2: p=[0]*L; q=[0]*M
            X=r.choice([0,1,4,8,15,16,17,32,33,47,64,65,80,130]); Y=r.choice([X,X,X,X,r.randint(0,X+2)]); hx=r.choice([0,1,3,2**32-1]); x=[r.randint(0,hx) for _ in range(X)]; y=(x+[1]*Y)[:Y]
            if r.random()<.3: x.sort(); y=(x+[1]*Y)[:Y]
            if y and r.random()<.7: y[r.randrange(Y)]^=1
            out=[r.randint(0,9) for _ in range(r.choice([X,X,0,X+3,X//2]))]
            n=r.choice([0,0,1,2,3,L,X,r.randint(0,X+1),r.choice([MAX,MAX-3,2**63])]); m=r.choice([X,X,X//2,L,0,1,r.randint(0,X+1),r.choice([X,MAX])])
            j=lambda v:','.join(map(str,v)); o.append(f'f{f} u8s:{j(p)} u8s:{j(q)} u32s:{j(x)} u32s:{j(y)} u32s:{j(out)} us:{n} us:{m}')
    return o
def table(fs):
    t='static unsigned long long call(int id, arg *a) {\n    makoto_2rv_slice_uint8_t p = { a[0].b, a[0].n }, q = { a[1].b, a[1].n };\n    makoto_2rv_slice_uint32_t x = { a[2].b, a[2].n }, y = { a[3].b, a[3].n }, o = { a[4].b, a[4].n };\n    switch (id) {\n'
    for f in fs: t+=f'    case {f}: return makoto_2rv_4main_f{f}(&p, &q, &x, &y, &o, a[5].v, a[6].v);\n'
    return t+'    }\n    return 0;\n}\n'
def run(seed,count,per,outdir,st,vs):
    d=f'{outdir}/s{seed}_02'; os.makedirs(d,exist_ok=True); drv=lambda v:f'{R}/target-drv-{v}/debug/drv'
    src,dropped=front(drv('opt'),'02',gen_h.module(seed,count),f'{d}/x.mkt')
    fs=sorted(int(x) for x in re.findall(r'pub fn f(\d+)\(',src)); lines=inputs(random.Random(seed^0x5eed),fs,per)
    open(f'{d}/in.txt','w').write('\n'.join(lines)+'\n'); open(f'{d}/table.inc','w').write(table(fs))
    subprocess.run([drv('opt'),'interp','02',f'{d}/x.mkt',f'{d}/in.txt',f'{d}/interp.txt','60000'],check=True)
    I=open(f'{d}/interp.txt').read().splitlines(); keep=[k for k,x in enumerate(I) if x[0]=='R']; open(f'{d}/in_san.txt','w').write(''.join(lines[k]+'\n' for k in keep))
    fsrc={int(m.group(1)):m.group(0) for m in re.finditer(r'pub fn f(\d+)\(.*?\n?\}\n',src,re.S)}
    st['functions']+=len(fs); st['dropped']+=dropped; st['inputs']+=len(lines); st['interp returned']+=len(keep); bad=collections.Counter(); ex={}
    for mode in ('release','checked'):
        O={}; B={}
        for v in vs:
            subprocess.run([drv(v),'emit','02',mode,f'{d}/{v}',f'{d}/x.mkt'],check=True)
            fl=['clang','-std=c11','-fwrapv','-fno-strict-aliasing']
            subprocess.run(fl+['-O2','-Wall','-Wextra','-Werror','-include',f'{R}/alloc.h','-Dmalloc=cnt_malloc','-Dcalloc=cnt_calloc','-Drealloc=cnt_realloc','-Dfree=cnt_free','-Dexit=my_exit','-Dfwrite=my_fwrite','-c',f'{d}/{v}.c','-o',f'{d}/{v}.o'],check=True)
            subprocess.run(fl+['-O2','-w',f'-DLIBH="{v}.h"','-I',d,f'{R}/harness_h.c',f'{d}/{v}.o','-o',f'{d}/{v}.exe'],check=True)
            subprocess.run([f'{d}/{v}.exe',f'{d}/in.txt',f'{d}/{v}.txt'],check=True); O[v]=open(f'{d}/{v}.txt').read().splitlines(); st[f'{mode} {v} allocations']+=int(O[v].pop().split()[1]); os.remove(f'{d}/{v}.exe'); os.remove(f'{d}/{v}.o')
            B[v]=fuzz_c.bodies(open(f'{d}/{v}.c').read())
            if v!='base' and mode=='release':
                sf=['-O1','-w','-DSAN','-fsanitize=address,undefined','-fno-sanitize-recover=all']
                subprocess.run(fl+sf+['-include',f'{R}/alloc.h','-Dmalloc=cnt_malloc','-Dcalloc=cnt_calloc','-Drealloc=cnt_realloc','-Dfree=cnt_free','-c',f'{d}/{v}.c','-o',f'{d}/san.o'],check=True)
                subprocess.run(fl+sf+[f'-DLIBH="{v}.h"','-I',d,f'{R}/harness_h.c',f'{d}/san.o','-o',f'{d}/san.exe'],check=True); os.remove(f'{d}/san.o')
                p=subprocess.run([f'{d}/san.exe',f'{d}/in_san.txt',f'{d}/san.txt'],capture_output=True,text=True); S=open(f'{d}/san.txt').read().splitlines()
                if p.returncode or S[:-1]!=[O[v][k] for k in keep]: st[f'SAN {v} FAIL']+=1; print('SAN',d,v,p.stderr[:800],flush=True)
                else: st[f'sanitized {v} inputs']+=len(keep)
                os.remove(f'{d}/san.exe')
            assert len(O[v])==len(lines)==len(I),(d,v,len(O[v]))
        ch={f for f in B['opt'] if B['opt'][f]!=B['base'].get(f)}; st[f'{mode} changed']+=len(ch)
        if mode=='release': [st.update({f'skip calls {v}':sum(1 for f in B[v] if re.search(r'mk_(same|order|shared)_bytes\(',B[v][f])), f'grouped compare with owned slots {v}':sum('different |=' in b and 'mk_exit: ;' in b for b in B[v].values())}) for v in vs]; st['grouped compare with owned slots']+=sum('if (different) return' in b and 'mk_exit: ;' in b for b in B['opt'].values())
        for k,(l,i) in enumerate(zip(lines,I)):
            f=int(l.split()[0][1:]); st[f'{mode} inputs on changed']+=f in ch
            for v in vs:
                a,leak=O[v][k].rsplit(' |',1); base=O['base'][k].rsplit(' |',1)[0]
                kind=None
                if i[0]=='R' and a!='T' and a.split()!=i.split(): kind='WRONG'
                elif a!=base and 'T' not in (a,base): kind='BASE-DIFF'
                elif leak!='0': kind='LEAK'
                if kind: bad[(mode,v,kind)]+=1; ex.setdefault((mode,v,kind,f),(l,i,O['base'][k],O[v][k]))
    for k,c in bad.items(): st[' '.join(k)]+=c
    for (mode,v,kind,f),x in ex.items():
        st[f'{mode} {v} {kind} functions']+=1; open(f'{outdir}/bad.txt','a').write(f'==== {d} f{f} {mode} {v} {kind}\n{fsrc[f]}{x[0]}\n  interp {x[1]}\n  base   {x[2]}\n  {v}    {x[3]}\n')
if __name__=='__main__':
    out=sys.argv[1]; os.makedirs(out,exist_ok=True); st=collections.Counter()
    for s in range(int(sys.argv[2]),int(sys.argv[3])): run(s,int(sys.argv[4]),int(sys.argv[5]),out,st,sys.argv[6].split(',')); json.dump(st,open(f'{out}/stats_{sys.argv[2]}.json','w'),indent=1)
    print(json.dumps(st,indent=1))
