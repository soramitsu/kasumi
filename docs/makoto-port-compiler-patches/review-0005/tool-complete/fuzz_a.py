import json, os, random, re, subprocess, sys, collections
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'
sys.path.insert(0,R)
import gen_a
MAX=2**64-1
def scal(r,L):
    return r.choice([0,0,0,0,1,1,2,3,L,L,L,L,max(L-1,0),L+1,L//2,L//2,max(L-2,0),r.randint(0,L+3),r.randint(0,L+3),MAX,MAX-1,MAX-r.randint(0,40),2**63,2**32,2*L])
def inputs(r,count,per):
    out=[]
    for f in range(count):
        for _ in range(per):
            L=r.choice([0,1,2,3,4,5,6,7,8,9,12,15,16,17,24,31,32,33,34,40,41,47,63,64,65,66,72,80,97,130])
            A=r.choice([[0],[0],[7],[255],[0,255],[127,128],range(256),[1,2,3]]); A=list(A)
            a=scal(r,L) if r.random()<.6 else r.randint(0,5); b=scal(r,L) if r.random()<.6 else r.choice([a,0,1,2,3])
            s=[r.choice(A) for _ in range(L)]
            mode=r.random()
            pa=a if a<200 else 0; pb=b if b<200 else 0
            if mode<.5:
                p=[r.choice(A) for _ in range(pa)]+s; q=[r.choice(A) for _ in range(pb)]+s
            else: p=list(s); q=list(s)
            if r.random()<.75 and q:
                for _ in range(r.choice([1,1,1,2,3])):
                    k=r.randrange(len(q)) if r.random()<.7 else max(0,len(q)-1-r.randrange(9))
                    if k<len(q): q[k]=r.choice([0,1,127,128,255,(q[k]+1)%256,r.randrange(256)])
            if r.random()<.3: q=q[:max(0,len(q)-r.randint(0,9))]
            if r.random()<.2: p=p[:max(0,len(p)-r.randint(0,9))]
            m=scal(r,r.choice([L,len(p),len(q)])); n=scal(r,r.choice([L,len(p),len(q)]))
            c=r.choice([0,1,2,3,4,5,8,L,2**32-1,r.randint(0,99)])
            w=scal(r,L); t=scal(r,L); u=r.choice([0,1,2**32-1])
            out.append(f'f{f} u8s:{",".join(map(str,p))} u8s:{",".join(map(str,q))} us:{a} us:{b} us:{m} us:{n} u32:{c} us:{w} us:{t} u32:{u}')
    return out
def front(drv,prof,src,path):
    """Remove functions the front end rejects."""
    dropped=0
    while True:
        open(path,'w').write(src)
        x=subprocess.run([drv,'emit',prof,'release',path[:-4]+'_opt',path],capture_output=True,text=True)
        if x.returncode==0: return src,dropped
        if x.returncode!=3: raise SystemExit('emit failed: '+x.stderr[:2000])
        los=[int(v) for v in re.findall(r'lo: (\d+)',x.stderr)]
        spans=[(m.start(),m.end()) for m in re.finditer(r'pub fn f\d+\(.*?\n\}\n',src,re.S)]
        bad=[s for s in spans if any(s[0]<=l<s[1] for l in los)]
        if not bad: raise SystemExit('front: '+x.stderr[:2000])
        for s in reversed(bad): src=src[:s[0]]+src[s[1]:]; dropped+=1
def table(fs):
    t='static void call(int id, arg *a, FILE *out) {\n    slice8 p = { a[0].b, a[0].n }, q = { a[1].b, a[1].n };\n    uint64_t w = a[7].v, t = a[8].v; uint32_t u = (uint32_t)a[9].v; uint64_t r = 0;\n    switch (id) {\n'
    for f in fs: t+=f'    case {f}: r = makoto_2rv_4main_f{f}(&p, &q, a[2].v, a[3].v, a[4].v, a[5].v, (uint32_t)a[6].v, &w, &t, &u); break;\n'
    return t+'    }\n    fprintf(out, "R %llu %llu %llu %u\\n", (unsigned long long)r, (unsigned long long)w, (unsigned long long)t, u);\n}\n'
RSMAIN='''
fn main(){ std::panic::set_hook(Box::new(|_|{}));
 let text=std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap(); let mut out=String::new();
 for l in text.lines(){ let mut it=l.split_whitespace(); let id:u32=it.next().unwrap()[1..].parse().unwrap();
  let v:Vec<&str>=it.map(|x|x.split_once(':').unwrap().1).collect();
  let by=|s:&str|s.split(',').filter(|x|!x.is_empty()).map(|x|x.parse::<u8>().unwrap()).collect::<Vec<u8>>().into_boxed_slice();
  let (p,q)=(by(v[0]),by(v[1])); let us=|i:usize|v[i].parse::<usize>().unwrap();
  let c:u32=v[6].parse().unwrap();
  let run=|k:u8|{ let (mut w,mut t,mut u)=(us(7),us(8),v[9].parse::<u32>().unwrap());
   let r=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||call(k,id,&p,&q,us(2),us(3),us(4),us(5),c,&mut w,&mut t,&mut u)));
   match r { Ok(None)=>"N".to_string(), Ok(Some(r))=>format!("R {r} {w} {t} {u}"), Err(_)=>format!("P {w} {t} {u}") } };
  out.push_str(&run(0)); out.push('|'); out.push_str(&run(1)); out.push('\\n'); }
 std::fs::write(std::env::args().nth(2).unwrap(),out).unwrap(); }
'''
KNOWN=collections.Counter()
def rust(d,name):
    defs={}
    for v in ('base','opt'):
        t=open(f'{d}/{name}_{v}.rs').read(); defs[v]={int(m.group(1)):m.group(2) for m in re.finditer(r'//@ makoto_2rv_4main_f(\d+)\n(.*?)(?=//@ |\Z)',t,re.S)}
        for i,x in list(defs[v].items()):
            y=re.sub(r'(?<![\w&)])\*(v\d+)\.',r'(*\1).',x)
            if y!=x: KNOWN[v]+=1; defs[v][i]=y
    s='#![allow(warnings)]\n'
    arms=['','']
    for k,v in enumerate(('base','opt')):
        s+=f'mod {v} {{\n'+''.join(f'pub mod f{i} {{ {x} }}\n' for i,x in defs[v].items())+'}\n'
        arms[k]=''.join(f'({k},{i})=>{v}::f{i}::makoto_2rv_4main_f{i}(p,q,a,b,m,n,c,w,t,u),\n' for i in defs[v])
    s+='fn call(k:u8,id:u32,p:&[u8],q:&[u8],a:usize,b:usize,m:usize,n:usize,c:u32,w:&mut usize,t:&mut usize,u:&mut u32)->Option<usize>{Some(match (k,id){\n'+arms[0]+arms[1]+'_=>return None})}\n'+RSMAIN
    open(f'{d}/{name}_h.rs','w').write(s)
    return defs
def run(seed,count,per,prof,outdir,stats,sanitize=False,dorust=True):
    d=f'{outdir}/s{seed}_{prof}'; os.makedirs(d,exist_ok=True)
    src=gen_a.module(seed,count,prof)
    opt,base=f'{R}/target-drv-{os.environ.get("OPTDRV","opt")}/debug/drv',f'{R}/target-drv-base/debug/drv'
    src,dropped=front(opt,prof,src,f'{d}/x.mkt')
    subprocess.run([base,'emit',prof,'release',f'{d}/x_base',f'{d}/x.mkt'],check=True)
    fs=sorted(int(x) for x in re.findall(r'pub fn f(\d+)\(',src))
    r=random.Random(seed^0x5eed); lines=[l for l in inputs(r,count,per) if int(l.split()[0][1:]) in set(fs)]
    open(f'{d}/in.txt','w').write('\n'.join(lines)+'\n')
    open(f'{d}/table.inc','w').write(table(fs))
    subprocess.run([opt,'interp',prof,f'{d}/x.mkt',f'{d}/in.txt',f'{d}/interp.txt','20000'],check=True)
    ps=[]
    vs=[('base',[]),('opt',[])]+([('san',['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all','-DSAN'])] if sanitize else [])
    for v,fl in vs:
        lib='opt' if v=='san' else v
        ps.append(subprocess.Popen(['clang','-std=c11','-O2','-fwrapv','-fno-strict-aliasing','-Wall','-Wextra','-Werror']+fl+['-DTLIMIT=30000','-DLIBH="x_opt.h"','-DSLICE8=makoto_2rv_slice_uint8_t','-I',d,f'{R}/harness.c',f'{d}/x_{lib}.c','-o',f'{d}/h_{v}'],stderr=open(f'{d}/cc_{v}.log','w')))
    if dorust:
        defs=rust(d,'x'); rp=subprocess.Popen(['rustc','--edition','2021','-O','-C','codegen-units=8',f'{d}/x_h.rs','-o',f'{d}/h_rs'],stderr=open(f'{d}/rustc.log','w'),cwd=d)
        stats['rust defs opt']+=len(defs['opt']); stats['rust defs base']+=len(defs['base'])
        stats['rust skips']+=sum(('let shared' in x) for x in defs['opt'].values())
        if set(defs['opt'])!=set(defs['base']): print('RUST DEFS DIFFER',d,set(defs['base'])^set(defs['opt']))
    for p,(v,_) in zip(ps,vs):
        if p.wait(): print('CC FAIL',d,v,open(f'{d}/cc_{v}.log').read()[:800]); stats['cc fail']+=1; return
        if v=='san':
            keep=[k for k,x in enumerate(open(f'{d}/interp.txt').read().splitlines()) if x[0]=='R']
            open(f'{d}/in_san.txt','w').write(''.join(lines[k]+'\n' for k in keep))
            subprocess.run([f'{d}/h_{v}',f'{d}/in_san.txt',f'{d}/{v}.txt'],stderr=open(f'{d}/run_{v}.log','w')); continue
        subprocess.run([f'{d}/h_{v}',f'{d}/in.txt',f'{d}/{v}.txt'],stderr=open(f'{d}/run_{v}.log','w'))
    I,B,O=[open(f'{d}/{x}.txt').read().splitlines() for x in ('interp','base','opt')]
    S0=open(f'{d}/san.txt').read().splitlines() if sanitize else []
    S=dict(zip(keep,S0)) if sanitize else {}
    copt=open(f'{d}/x_opt.c').read()
    body={int(m.group(1)):m.group(0) for m in re.finditer(r'\n(?:static[^\n]*) mk_fn(\d+)\([^\n]*\{\n.*?\n\}',copt,re.S)}
    wrap={int(a):int(b) for a,b in re.findall(r'makoto_2rv_4main_f(\d+)\([^\n]*\{\n    return mk_fn(\d+)\(',copt)}
    trig={f for f in fs if 'mk_same_bytes(' in body[wrap[f]] or 'mk_order_bytes(' in body[wrap[f]] or 'mk_shared_bytes(' in body[wrap[f]]}
    stats['functions']+=len(fs); stats['dropped']+=dropped; stats['C skips']+=len(trig); stats['inputs']+=len(lines)
    for h in ('mk_same_bytes(','mk_order_bytes(','mk_shared_bytes('): stats[h]+=sum(h in body[wrap[f]] for f in fs)
    fsrc={int(m.group(1)):m.group(0) for m in re.finditer(r'pub fn f(\d+)\(.*?\n\}\n',src,re.S)}
    bad=collections.OrderedDict()
    if not(len(I)==len(B)==len(O)==len(lines)): print('LEN',d,len(lines),len(I),len(B),len(O)); stats['len']+=1
    if sanitize and len(S0)!=len(keep): print('SAN',d,len(S0),len(keep),open(f'{d}/run_san.log').read()[:600]); stats['san fail']+=1
    for k,l in enumerate(lines):
        if k>=min(len(I),len(B),len(O)): break
        f=int(l.split()[0][1:])
        i,b,o=I[k],B[k],O[k]
        if f in trig: stats['inputs on skips']+=1
        if i[0]=='R':
            stats['interp returned']+=1
            if f in trig: stats['returned on skips']+=1
            if o!=i and 'T' not in (b,o): bad.setdefault(f,[]).append((k,'interp',i,b,o))
            elif b!=i and b!='T': stats['BASE differs from interp']+=1
        else:
            stats['interp '+i[:9]]+=1
        if b!=o and 'T' not in (b,o): bad.setdefault(f,[]).append((k,'base-vs-opt',i,b,o))
        elif b!=o: stats['timeout differs']+=1
        if k in S: stats['sanitized inputs']+=1
        if k in S and S[k]!=o and 'T' not in (S[k],o): bad.setdefault(f,[]).append((k,'san',i,S[k],o))
    if dorust:
        if rp.wait(): print('RUSTC FAIL',d,open(f'{d}/rustc.log').read()[:1500]); stats['rustc fail']+=1
        else:
            subprocess.run([f'{d}/h_rs',f'{d}/in.txt',f'{d}/rs.txt'])
            for k,(l,x) in enumerate(zip(lines,open(f'{d}/rs.txt').read().splitlines())):
                f=int(l.split()[0][1:]); b,o=x.split('|')
                if o!='N': stats['rust inputs']+=1
                if b!=o: bad.setdefault(f,[]).append((k,'rust base-vs-opt',I[k],b,o))
                elif I[k][0]=='R' and o!='N' and o!=I[k]: bad.setdefault(f,[]).append((k,'rust-interp',I[k],b,o))
                if o[0]=='P': stats['rust panics']+=1
    for f,xs in bad.items():
        stats['BAD functions']+=1
        kinds=collections.Counter(x[1]+(' (interp fault)' if x[2][0]!='R' else '') for x in xs)
        tag='BIG' if 'as Big' in fsrc[f] else 'OTHER'
        stats['BAD '+tag]+=1
        with open(f'{outdir}/bad.txt','a') as g: g.write(f'==== {d} f{f} {tag} {dict(kinds)}\n{fsrc[f]}\n'+'\n'.join(f'{lines[x[0]]}\n   {x[1:]}' for x in xs[:4])+'\n')
        if tag!='BIG': print('BAD',d,f'f{f}',dict(kinds))
    for x in ('h_base','h_opt','h_san','h_rs'):
        if os.path.exists(f'{d}/{x}'): os.remove(f'{d}/{x}')
if __name__=='__main__':
    out=sys.argv[1]; s0,s1=int(sys.argv[2]),int(sys.argv[3]); prof=sys.argv[4]; count,per=int(sys.argv[5]),int(sys.argv[6]); san='san' in sys.argv; norust='norust' in sys.argv
    os.makedirs(out,exist_ok=True); st=collections.Counter()
    for s in range(s0,s1):
        run(s,count,per,prof,out,st,san,not norust)
        json.dump(st,open(f'{out}/stats_{prof}_{s0}.json','w'),indent=1)
    st['rust *v. precedence (would not compile)']=KNOWN['opt']; st['same in base']=KNOWN['base']; json.dump(st,open(f'{out}/stats_{prof}_{s0}.json','w'),indent=1)
    print(json.dumps(st,indent=1))
