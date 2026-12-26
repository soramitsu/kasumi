import sys,os,re,subprocess,random,collections,json
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; sys.path.insert(0,R)
import gen_own
def inputs(r,fs,per):
    o=[]; j=lambda v:','.join(map(str,v))
    for f in fs:
        for k in range(per):
            L=r.choice([0,1,2,8,15,16,17,18,31,32,33,34,40,47,48,49,50,64,65,66,80,100]); d=r.randrange(L+1)
            p=[100]*L; q=p[:]; X=[0]*L if r.random()<.6 else sorted(r.choice([0,2,4]) for _ in range(L)); y=X[:]
            if d<L:
                v=r.choice([7,99,101,200]); (p if r.random()<.5 else q)[d]=v; (X if r.random()<.4 else y)[d]=r.choice([1,1,9,4])
            if r.random()<.1: q=q[:r.randrange(L+1)]
            out=[5]*r.choice([L,L//2,0]); n=r.choice([0,1,2,5,8]); m=max(0,L-n)
            o.append(f'f{f} u8s:{j(p)} u8s:{j(q)} u32s:{j(X)} u32s:{j(y)} u32s:{j(out)} us:{n} us:{m}')
    return o
def run(seed,count,per,outdir,st,vs):
    d=f'{outdir}/s{seed}'; os.makedirs(d,exist_ok=True); drv=lambda v:f'{R}/target-drv-{v}/debug/drv'
    src=gen_own.module(seed,count); tag={int(m.group(4)):m.group(1,2,3) for m in re.finditer(r'// (\w+) (\w+) (\w+)\npub fn f(\d+)\(',src)}
    # a library cannot export the thread effect
    parts=re.split(r'(?=// \w+ \w+ \w+\npub fn f)',src); lib=''.join(p if i==0 or 'uses thread' not in p.split('\n')[1] else p[p.index('\nfn in'):] if '\nfn in' in p else '\n' for i,p in enumerate(parts))
    if not lib.rstrip().endswith('fn main() {}'): lib+='\nfn main() {}\n'
    for unit,text in [u for u in (('exe',src),('library',lib)) if u[0] in os.environ.get('UNITS','exe,library')]:
        open(f'{d}/{unit}.mkt','w').write(text); fs=sorted(int(x) for x in re.findall(r'pub fn f(\d+)\(',text)); lines=inputs(random.Random(seed),fs,per); open(f'{d}/{unit}.in','w').write('\n'.join(lines)+'\n')
        x=subprocess.run([drv(vs[0]),'interp','02',f'{d}/{unit}.mkt',f'{d}/{unit}.in',f'{d}/{unit}.interp','400000'],capture_output=True,text=True)
        I=open(f'{d}/{unit}.interp').read().splitlines() if x.returncode==0 else None
        if I is None: print('INTERP',unit,x.stderr[-300:]); I=['?']*len(lines)
        st[f'{unit} functions']+=len(fs); st[f'{unit} inputs']+=len(lines)
        for mode in ('release','checked'):
            res={}
            for v in vs:
                c=f'{d}/{unit}_{mode}_{v}'
                if unit=='exe':
                    subprocess.run([drv(v),'exe','02',mode,c,f'{d}/{unit}.mkt'],check=True); names={b:a for a,b in (l.split(' ',1) for l in open(c+'.names').read().splitlines())}; fn=lambda f:'mk_fn'+names[f'f{f}']; S='mk_slice_'
                else:
                    subprocess.run([drv(v),'emit','02',mode,c,f'{d}/{unit}.mkt'],check=True); fn=lambda f:f'makoto_2rv_4main_f{f}'; S='mk_slice_'
                t='static unsigned long long call(int id, arg *a) {\n'+f' {S}uint8_t p = {{ a[0].b, a[0].n }}, q = {{ a[1].b, a[1].n }}; {S}uint32_t x = {{ a[2].b, a[2].n }}, y = {{ a[3].b, a[3].n }}, o = {{ a[4].b, a[4].n }};\n switch (id) {{\n'+''.join(f' case {f}: return {fn(f)}(&p, &q, &x, &y, &o, a[5].v, a[6].v);\n' for f in fs)+' }\n return 0;\n}\n'
                open(c+'.inc','w').write(t)
                body=open(c+'.c').read(); st[f'{unit} {mode} {v} bodies with grouped compare and exit slots']+=sum('different |=' in b and 'mk_exit: ;' in b for b in body.split('\n}\n'))
                for l in body.split('\n'):
                    if '(different)' in l: st[f'{unit} {mode} {v} text: '+re.sub(r'\d+','N',l.strip())]+=1
                rt=[x for x,y in (('-DRTHEAP','extern void *mk_heap_alloc'),('-DRTTASK','extern uint64_t mk_rt_spawn'),('-DRTLOCK','extern void mk_rt_lock')) if y in body]
                for san in (False,True):
                    # warnings of the unit itself stay errors
                    fl=['clang','-std=c11','-fwrapv','-fno-strict-aliasing','-Wall','-Wextra','-Werror','-Wno-unused-function','-Wno-macro-redefined',f'-DUNIT="{c}.c"',f'-DTABLE="{c}.inc"',f'{R}/harness_x.c','-o',c+'.x']+rt+(['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all'] if san else ['-O2'])
                    p=subprocess.run(fl,capture_output=True,text=True)
                    if p.returncode: print('CC',c,san,p.stderr[:900],flush=True); st['CC FAIL']+=1; break
                    p=subprocess.run([c+'.x',f'{d}/{unit}.in',c+'.out'],capture_output=True,text=True)
                    o=open(c+'.out').read().splitlines()
                    if p.returncode: print('RUN',c,san,p.stderr[:900],flush=True); st[f'{v} RUN FAIL']+=1; break
                    st[f'{unit} {mode} {v} allocations']+=int(o.pop().split()[1])
                    if san and o!=res[v]: st[f'{v} SAN DIFF']+=1; print('SANDIFF',c)
                    res[v]=o; st['sanitized inputs' if san else 'plain inputs']+=len(o)
                os.remove(c+'.x') if os.path.exists(c+'.x') else None
            for k,(l,i) in enumerate(zip(lines,I)):
                f=int(l.split()[0][1:]); b,bl=res[vs[0]][k].rsplit('|',1)
                if i[0]=='R': st[f'{unit} interp compared']+=1
                else: st[f'{unit} interp {i[:12]}']+=1
                for v in vs:
                    a,al=res[v][k].rsplit('|',1)
                    if i[0]=='R' and a.split()!=i.split() or a!=b:
                        st[f'{unit} {mode} {v} WRONG']+=1; open(f'{outdir}/bad.txt','a').write(f'WRONG {d} {unit} {mode} {v} f{f} {tag[f]}\n {l}\n I {i}\n B {b}\n V {a}\n')
                    if al!='0':
                        st[f'{unit} {mode} {v} LEAK']+=1; st[f'leak {v} owner {tag[f][0]} | {tag[f][1]} | {unit}']+=1
                        open(f'{outdir}/leaks.txt','a').write(f'{v} {unit} {mode} {" ".join(tag[f])} len {l.split()[3].count(",")+1} {al}\n')
if __name__=='__main__':
    out=sys.argv[1]; os.makedirs(out,exist_ok=True); st=collections.Counter()
    for s in range(int(sys.argv[2]),int(sys.argv[3])): run(s,int(sys.argv[4]),int(sys.argv[5]),out,st,sys.argv[6].split(',')); json.dump(st,open(f'{out}/stats_{sys.argv[2]}.json','w'),indent=1,sort_keys=True)
    print(json.dumps(st,indent=1,sort_keys=True))
