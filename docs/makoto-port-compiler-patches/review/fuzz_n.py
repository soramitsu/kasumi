"""gen_n programs: interpreter, C (base, landed, series, series with sanitizers), checked C (base, series) and inline Rust (base, landed, series)."""
import json,os,random,re,subprocess,sys,collections
R='/private/tmp/claude-501/s/487294313792/scratchpad/cgen-review'; sys.path.insert(0,R)
import gen_n,importlib
GEN=importlib.import_module(os.environ.get('GEN','gen_n')); EARLY=os.environ.get('GEN') in('gen_e','gen_w')
from fuzz_a import front
MODE=gen_n.MODE; MAX=2**64-1; drv=lambda v:f'{R}/target-drv-{v}/debug/drv'; VS=os.environ.get('VS','base,opt,ser').split(',')
def scal(r,L): return r.choice([0,0,0,0,1,1,2,3,L,L,L,L,max(L-1,0),L+1,L//2,max(L-2,0),r.randint(0,L+3),r.randint(0,L+3),MAX,MAX-1,MAX-r.randint(0,40),2**63,2**32,2**32+L,2**31,65536,65536+L,256,256+L,2*L])
def inputs(r,fs,per):
    out=[]; j=lambda v:','.join(map(str,v))
    for f in fs:
        for _ in range(per):
            L=r.choice([0,1,2,3,5,7,8,9,15,16,17,24,31,32,33,34,40,48,63,64,65,72,97,130,130,260,300]); A=r.choice([[0],[7],[255],[127,128],[1,2,3],list(range(256))]); calm=r.random()<.6
            a,b=(r.choice([0,0,1,2,3]),r.choice([0,0,1,2,3])) if calm else (scal(r,L),scal(r,L))
            st=[r.choice(A) for _ in range(L)]; p=[r.choice(A) for _ in range(a if a<9 and r.random()<.5 else 0)]+st; q=[r.choice(A) for _ in range(b if b<9 and r.random()<.5 else 0)]+st
            if r.random()<.75 and q:
                for _ in range(r.choice([1,1,2])):
                    k=(min(len(q)-1,r.choice([0,0,1,1,2,3])+(b if b<9 and r.random()<.5 else 0)) if EARLY and r.random()<.35 else r.randrange(len(q)) if r.random()<.6 else max(0,len(q)-1-r.randrange(9))); q[k]=r.choice([0,1,127,128,255,(q[k]+1)%256])
            if r.random()<.2: q=q[:max(0,len(q)-r.randint(0,9))]
            u=r.random(); s=list(p) if u<.25 else p[r.randrange(len(p)+1):] if u<.45 else p[:r.randrange(len(p)+1)] if u<.6 else [] if u<.68 else [r.randrange(256) for _ in range(r.choice([L,L,L+4,max(L-1,0),L//2,1,16]))]
            n=len(p) if r.random()<.35 else scal(r,L); m=len(q) if r.random()<.35 else scal(r,L)
            sg=lambda:r.choice([0,1,-1,2,L,-L,L-1,L+1,-3,r.randint(-L-2,L+2),2**63-1,-2**63,-2**63+1,-2**63+r.randint(0,40),2**32,-2**32,255,-128]) if not calm else r.choice([0,0,1,-1,L,L,L+2,2])
            g=r.choice([0,1,2,3,L,L+1,2**32-1,2**31,r.randint(0,L+2),2**32-1-r.randint(0,20)]); k=r.choice([0,1,3,L%256,255,250,r.randrange(256)])
            w=r.choice([0,0,1,2,L,L+1]) if calm else scal(r,L); t=r.choice([0,1,L]) if calm else scal(r,L); v=r.choice([0,1,2,L,L+1,2**32-1,g]); y=sg(); e=r.choice([0,1,2,L%256,255])
            l=f'f{f} u8s:{j(p)} u8s:{j(q)} u8s:{j(s)} us:{a} us:{b} us:{m} us:{n} i64:{sg()} i64:{sg()} u32:{g} u8:{k} us:{w} u64:{t} u32:{v} i64:{y} u8:{e}'
            if MODE=='c': l+=f' u32s:{j(r.randrange(2**32) for _ in range(r.choice([L,L,L+3,L//2,0,1])))} us:{r.choice([0,1,2,L,L+1,scal(r,L)])}'
            out.append(l)
    return out
def table(fs):
    S='makoto_2rv_slice_uint8_t'
    t=f'static unsigned long long call(int id, arg *a) {{\n {S} p = {{ a[0].b, a[0].n }}, q = {{ a[1].b, a[1].n }}, s = {{ a[2].b, a[2].n }};\n'
    if MODE=='c': t+=' makoto_2rv_slice_uint32_t z = { a[16].b, a[16].n }; uint64_t rl = a[17].v;\n'
    t+=' switch (id) {\n'
    for f in fs: t+=f' case {f}: return makoto_2rv_4main_f{f}(&p, &q, &s, a[3].v, a[4].v, a[5].v, a[6].v, (int64_t)a[7].v, (int64_t)a[8].v, (uint32_t)a[9].v, (uint8_t)a[10].v, (uint64_t *)&W, (uint64_t *)&T, &V, (uint64_t *)&Y, &F{", &z, &rl" if MODE=="c" else ""});\n'
    return t+' }\n return 0;\n}\n'
RS='''
fn main(){ std::panic::set_hook(Box::new(|_|{})); let text=std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap(); let mut out=String::new();
 for l in text.lines(){ let mut it=l.split_whitespace(); let id:u32=it.next().unwrap()[1..].parse().unwrap(); let v:Vec<&str>=it.map(|x|x.split_once(':').unwrap().1).collect();
  let by=|s:&str|s.split(',').filter(|x|!x.is_empty()).map(|x|x.parse::<u8>().unwrap()).collect::<Vec<u8>>().into_boxed_slice(); let (p,q0,s0)=(by(v[0]),by(v[1]),by(v[2]));
  let al=|x:&Box<[u8]>|->Option<(usize,usize)>{ if x.len()==0||x.len()>p.len(){return None} if p[p.len()-x.len()..]==x[..] {Some((p.len()-x.len(),p.len()))} else if p[..x.len()]==x[..] {Some((0,x.len()))} else {None} };
  let q:&[u8]=match al(&q0){Some((i,j))=>&p[i..j],None=>&q0}; let s:&[u8]=match al(&s0){Some((i,j))=>&p[i..j],None=>&s0};
  let us=|i:usize|v[i].parse::<usize>().unwrap();
  let run=|c:u8|{ let (mut w,mut t,mut vv,mut y,mut e)=(us(11),v[12].parse::<u64>().unwrap(),v[13].parse::<u32>().unwrap(),v[14].parse::<i64>().unwrap(),v[15].parse::<u8>().unwrap());
   let r=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||call(c,id,&p,q,s,us(3),us(4),us(5),us(6),v[7].parse().unwrap(),v[8].parse().unwrap(),v[9].parse().unwrap(),v[10].parse().unwrap(),&mut w,&mut t,&mut vv,&mut y,&mut e)));
   match r { Ok(None)=>"N".to_string(), Ok(Some(r))=>format!("R {r} {w} {t} {vv} {y} {e}"), Err(_)=>format!("P {w} {t} {vv} {y} {e}") } };
  let a:Vec<String>=(0..NV).map(run).collect(); out.push_str(&a.join("|")); out.push('\\n'); }
 std::fs::write(std::env::args().nth(2).unwrap(),out).unwrap(); }
'''
def rustdefs(path): return {int(m.group(1)):m.group(2) for m in re.finditer(r'//@ makoto_2rv_4main_f(\d+)\n(.*?)(?=//@ |\Z)',open(path).read(),re.S)}
def rust(d,st,vs):
    defs={v:rustdefs(f'{d}/x_{v}.rs') for v in vs}
    for v in vs:
        for i,x in list(defs[v].items()):
            y=re.sub(r'(?<![\w&)(])\*(v\d+)\.',r'(*\1).',x); y=re.sub(r'(?<=[(])\*(v\d+)\.(?=[a-z]\w*\()',r'(*\1).',y)
            if y!=x: st[f'rust deref defect {v}']+=1; defs[v][i]=y if v not in('ser','ear') else x
    s='#![allow(warnings)]\n'; arms=''
    for k,v in enumerate(vs):
        s+=f'mod {v} {{\n'+''.join(f'pub mod f{i} {{ {x} }}\n' for i,x in defs[v].items())+'}\n'
        arms+=''.join(f'({k},{i})=>{v}::f{i}::makoto_2rv_4main_f{i}(p,q,s,a,b,m,n,h,o,g,k,w,t,v,y,e),\n' for i in defs[v])
    s+=f'const NV:u8={len(vs)};\nfn call(c:u8,id:u32,p:&[u8],q:&[u8],s:&[u8],a:usize,b:usize,m:usize,n:usize,h:i64,o:i64,g:u32,k:u8,w:&mut usize,t:&mut u64,v:&mut u32,y:&mut i64,e:&mut u8)->Option<usize>{{Some(match (c,id){{\n'+arms+'_=>return None})}\n'+RS
    open(f'{d}/x_h.rs','w').write(s); return defs
BYTES=re.compile(r'mk_(same|order|shared)_bytes\(')
def bodies(c):
    body={int(m.group(1)):m.group(0) for m in re.finditer(r'\n(?:static[^\n]*) mk_fn(\d+)\([^\n]*\{\n.*?\n\}',c,re.S)}
    wrap={int(a):int(b) for a,b in re.findall(r'makoto_2rv_4main_f(\d+)\([^\n]*\{\n    return mk_fn(\d+)\(',c)}
    return {f:body[wrap[f]] for f in wrap}
def run(seed,count,per,prof,outdir,st):
    d=f'{outdir}/s{seed}_{prof}'; os.makedirs(d,exist_ok=True)
    src,dropped=front(drv(VS[-1]),prof,GEN.module(seed,count,prof),f'{d}/x.mkt'); os.replace(f'{d}/x_opt.c',f'{d}/x_tmp.c')
    for v in VS: subprocess.run([drv(v),'emit',prof,'release',f'{d}/x_{v}',f'{d}/x.mkt'],check=True)
    ck=['base',VS[-1]]
    for v in ck: subprocess.run([drv(v),'emit',prof,'checked',f'{d}/ck_{v}',f'{d}/x.mkt'],check=True)
    fs=sorted(int(x) for x in re.findall(r'pub fn f(\d+)\(',src)); fsrc={int(m.group(1)):m.group(0) for m in re.finditer(r'pub fn f(\d+)\(.*?\n\}\n',src,re.S)}
    lines=inputs(random.Random(seed^0xabc1),fs,per); open(f'{d}/in.txt','w').write('\n'.join(lines)+'\n'); open(f'{d}/table.inc','w').write(table(fs))
    subprocess.run([drv(VS[-1]),'interp',prof,f'{d}/x.mkt',f'{d}/in.txt',f'{d}/interp.txt','20000'],check=True); I=open(f'{d}/interp.txt').read().splitlines()
    keep=[k for k,x in enumerate(I) if x[0]=='R']; open(f'{d}/in_san.txt','w').write(''.join(lines[k]+'\n' for k in keep))
    W=['clang','-std=c11','-fwrapv','-fno-strict-aliasing','-Wall','-Wextra','-Werror']; ps={}
    for v in VS: ps[v]=subprocess.Popen(W+['-O2','-DTLIMIT=30000',f'-DLIBH="x_{v}.h"','-I',d,f'{R}/harness_n.c',f'{d}/x_{v}.c','-o',f'{d}/h_{v}'],stderr=open(f'{d}/cc_{v}.log','w'))
    ps['san']=subprocess.Popen(W+['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all','-DSAN','-DTLIMIT=30000',f'-DLIBH="x_{VS[-1]}.h"','-I',d,f'{R}/harness_n.c',f'{d}/x_{VS[-1]}.c','-o',f'{d}/h_san'],stderr=open(f'{d}/cc_san.log','w'))
    for v in ck:
        subprocess.run(W[:4]+['-w','-O2','-Dexit=my_exit','-Dfwrite=my_fwrite','-c',f'{d}/ck_{v}.c','-o',f'{d}/ck_{v}.o'],check=True)
        ps['ck_'+v]=subprocess.Popen(W[:4]+['-w','-O2','-DCK','-DTLIMIT=30000',f'-DLIBH="ck_{v}.h"','-I',d,f'{R}/harness_n.c',f'{d}/ck_{v}.o','-o',f'{d}/h_ck_{v}'],stderr=open(f'{d}/cc_ck_{v}.log','w'))
    rp=None
    if MODE=='rust':
        rv=[v for v in VS]; defs=rust(d,st,rv); rp=subprocess.Popen(['rustc','--edition','2021','-O','-C','codegen-units=8',f'{d}/x_h.rs','-o',f'{d}/h_rs'],stderr=open(f'{d}/rustc.log','w'),cwd=d)
        for v in rv: st[f'rust defs {v}']+=len(defs[v]); st[f'rust skips {v}']+=sum('let shared' in x for x in defs[v].values())
        if len({frozenset(x) for x in defs.values()})>1: print('RUST DEFS DIFFER',d); st['rust defs differ']+=1
    o={}
    for v,p in ps.items():
        if p.wait(): print('CC FAIL',d,v,open(f'{d}/cc_{v}.log').read()[:900],flush=True); st['cc fail']+=1; return
        subprocess.run([f'{d}/h_{v}',f'{d}/'+('in_san.txt' if v=='san' else 'in.txt'),f'{d}/{v}.txt'],stderr=open(f'{d}/run_{v}.log','w')); o[v]=open(f'{d}/{v}.txt').read().splitlines()
        if len(o[v])!=len(keep if v=='san' else lines): print('LEN',d,v,len(o[v]),open(f'{d}/run_{v}.log').read()[:900],flush=True); st['LEN FAIL '+v]+=1; return
    S=dict(zip(keep,o['san'])); tr={v:{f for f,b in bodies(open(f'{d}/x_{v}.c').read()).items() if BYTES.search(b)} for v in VS}; last=VS[-1]
    bd={v:bodies(open(f'{d}/ck_{v}.c').read()) for v in ck}; st['checked bodies changed']+=sum(bd[ck[0]][f]!=bd[ck[1]][f] for f in fs)
    st['functions']+=len(fs); st['dropped']+=dropped; st['inputs']+=len(lines)
    for v in VS: st[f'C skips {v}']+=len(tr[v])
    st['C settled']+=sum('skipped - 1;' in b for b in bodies(open(f'{d}/x_{VS[-1]}.c').read()).values()); st['C labelled first copies']+=len(set(re.findall(r'mk_first_s\d+: ;.*',open(f'{d}/x_{VS[-1]}.c').read())))
    if len(VS)>2:
        for f in sorted(tr[VS[1]]-tr[last]): open(f'{outdir}/refused.txt','a').write(f'==== {d} f{f}\n{fsrc[f]}\n')
        for f in sorted(tr[last]-tr[VS[1]]): open(f'{outdir}/newly.txt','a').write(f'==== {d} f{f}\n{fsrc[f]}\n')
    X=None
    if rp:
        if rp.wait() and not open(f'{d}/rustc.log').read(): st['rustc 1.95.0 aborted, 1.97.1 used']+=1; rp=subprocess.Popen(['rustc','+1.97.1','--edition','2021','-O','-C','codegen-units=8',f'{d}/x_h.rs','-o',f'{d}/h_rs'],stderr=open(f'{d}/rustc.log','w'),cwd=d)
        if rp.wait(): print('RUSTC FAIL',d,open(f'{d}/rustc.log').read()[:1500],flush=True); st['rustc fail']+=1
        else: open(f'{d}/in_rs.txt','w').write(''.join((l if I[k][0]!='L' and I[k][:10]!='F overflow' else re.sub(r'^f\d+','f0',l))+'\n' for k,l in enumerate(lines))); subprocess.run([f'{d}/h_rs',f'{d}/in_rs.txt',f'{d}/rs.txt']); X=[x.split('|') for x in open(f'{d}/rs.txt').read().splitlines()]
    bad=collections.OrderedDict()
    def flag(v,f,k,kind,*x): st[f'BAD {v} {kind}']+=1; bad.setdefault((v,f),[]).append((k,kind,*x))
    for k,l in enumerate(lines):
        f=int(l.split()[0][1:]); i=I[k]; ret=i[0]=='R'; st['interp '+('returned' if ret else i[:11])]+=1
        if ret and MODE=='c': i=' '.join(i.split()[:2]+[x for x in i.split()[2:]])
        for v in VS:
            if f in tr[v]: st[f'inputs on skips {v}']+=1
            c=o[v][k]; b=o['base'][k]
            if 'T' in (c,b): st['timeouts']+=1; continue
            if ret and c.split()!=i.split()[:len(c.split())]: flag(v,f,k,'C against the interpreter',i,b,c)
            elif c!=b:
                if not ret and ('S' in (b[0],c[0])) : st[f'release C differs where the interpreter faults, a crash in one {v}']+=1
                else: flag(v,f,k,'C against base',i,b,c)
        if k in S and S[k]!='T' and S[k]!=o[last][k]: flag(last,f,k,'sanitized C',i,S[k],o[last][k])
        cb,cs=o['ck_base'][k],o['ck_'+last][k]
        if 'T' not in (cb,cs):
            if cb!=cs: flag(last,f,k,'checked C against base',i,cb,cs)
            elif ret and cs.split()!=i.split()[:len(cs.split())]: flag(last,f,k,'checked C against the interpreter',i,cb,cs)
            st['checked faults' if cs[0]=='S' else 'checked returns']+=1
        if X:
            for v,x in zip(VS,X[k]):
                if x=='N': continue
                st[f'rust inputs {v}']+=1; st[f'rust panics {v}']+=x[0]=='P'
                if ret and x.split()!=i.split(): flag(v,f,k,'Rust against the interpreter',i,X[k][0],x)
                elif x!=X[k][0]: flag(v,f,k,'Rust against base',i,X[k][0],x)
    for (v,f),xs in bad.items():
        st[f'BAD functions {v}']+=1
        open(f'{outdir}/bad_{v}.txt','a').write(f'==== {d} f{f} {dict(collections.Counter(x[1] for x in xs))}\n{fsrc[f]}\n'+'\n'.join(f'{lines[x[0]]}\n   {x[1:]}' for x in xs[:3])+'\n')
        if v==last: print('BAD',d,f'f{f}',dict(collections.Counter(x[1] for x in xs)),flush=True)
    for x in os.listdir(d):
        if x.startswith('h_') or x.endswith(('.o','.txt','.dSYM')) and x!='in.txt' and not bad or x=='x_h.rs': subprocess.run(['rm','-rf',f'{d}/{x}'])
if __name__=='__main__':
    out=sys.argv[1]; os.makedirs(out,exist_ok=True); st=collections.Counter()
    for s in range(int(sys.argv[2]),int(sys.argv[3])): run(s,int(sys.argv[5]),int(sys.argv[6]),sys.argv[4],out,st); json.dump(st,open(f'{out}/stats_{sys.argv[4]}_{sys.argv[2]}.json','w'),indent=1,sort_keys=True)
    print(json.dumps(st,indent=1,sort_keys=True))
