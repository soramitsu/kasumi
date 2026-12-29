"""diff_r.py OUT SEED0 SEED1 COUNT CASES [VERSIONS]: inline Rust of base, cand and noskip on random and boundary inputs, in a release and in a
debug profile (overflow checks and debug assertions), and the interpreter on a sample. Also: C identical in base and cand, the same skipped loops."""
import sys,os,re,json,subprocess,collections
H=os.path.dirname(os.path.abspath(__file__)); W=os.path.dirname(H); sys.path.insert(0,H); sys.path.insert(0,W+'/tool')
import gen_r
from fuzz_a import front
DRV=lambda v:os.environ.get('DRV_'+v,f'{W}/target-drv-{v}/debug/drv')
def defs(path): return {m.group(1):m.group(2) for m in re.finditer(r'//@ makoto_2rv_4main_(f\d+)\n(.*?)(?=//@ |\Z)',open(path).read(),re.S)}
RS=r'''
struct R(u64);
impl R{ fn n(&mut self,k:usize)->usize{ let s=&mut self.0; *s^=*s<<13; *s^=*s>>7; *s^=*s<<17; ((*s>>11) % (k.max(1) as u64)) as usize } fn p<T:Copy>(&mut self,v:&[T])->T{ let i=self.n(v.len()); v[i] } }
struct Case{p:Box<[u8]>,q:Box<[u8]>,alias:Option<(usize,usize)>,s:Box<[u8]>,a:usize,b:usize,m:usize,n:usize,w:usize,t:u32}
const LENS:[usize;48]=[0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,15,16,16,16,17,17,18,19,20,23,24,25,30,31,32,33,34,39,40,41,47,48,49,56,63,64,65,72,79,96,127,130];
fn case(r:&mut R)->Case{
  let l=r.p(&LENS); let alpha:&[u8]=r.p(&[&[0][..],&[7],&[0,255],&[127,128],&[0,1,127,128,255],&[1,2,3]]);
  let x:Vec<u8>=(0..l).map(|_|r.p(alpha)).collect(); let mut y=x.clone(); let edges=[0u8,1,126,127,128,129,254,255];
  let mut d=l; if l>0 && r.n(4)!=0 { d=match r.n(6){0=>r.n(l),1=>l-1,2=>0,3=>r.n(l.min(16)),4=>15.min(l-1)+0,_=>16.min(l-1)}; let o=y[d]; while y[d]==o { y[d]=r.p(&edges); }
    if d+1<l && r.n(2)==0 { let k=d+1+r.n(l-d-1); y[k]=if y[d]>x[d] {0} else {255}; } }
  let pads=[0usize,0,0,1,2,3,5,8,16]; let (pa,pb)=(r.p(&pads),r.p(&pads)); let tails=[0usize,0,0,0,1,2,7,8,16,17]; let (ta,tb)=(r.p(&tails),r.p(&tails));
  let mut fill=|n:usize,r:&mut R|->Vec<u8>{ (0..n).map(|_|r.p(alpha)).collect() };
  let (mut a,mut b); let mut p=fill(pa,r); p.extend(&x); a=pa; let mut q; let mut alias=None;
  match r.n(5){
    0|1=>{ p.extend(fill(ta,r)); q=fill(pb,r); q.extend(&y); q.extend(fill(tb,r)); b=pb; }
    2|3=>{ let g=r.p(&pads); p.extend(fill(g,r)); b=p.len(); p.extend(&y); p.extend(fill(ta,r)); q=vec![]; alias=Some((0,p.len())); }
    _=>{ let k=r.n(l+2).min(9); let per=k.max(1); let e=p.len(); for i in pa..e { if i>=pa+per { p[i]=p[i-per]; } } if l>0&&r.n(3)!=0 { let j=pa+r.n(l); p[j]=r.p(&edges); } p.extend(fill(ta,r)); b=a+k; q=vec![]; let lo=if r.n(2)==0 {0} else {r.n(p.len()+1).min(b)}; alias=Some((lo,p.len())); b=b-lo.min(b); } }
  let near=[l,l,l,l,l,l,l.wrapping_sub(1),l+1,d,d+1,0,1,2,16,17,15,l+9,2*l,usize::MAX,usize::MAX-r.n(40),1<<63,1<<32];
  let (mut m,mut n)=(r.p(&near),r.p(&near)); if r.n(2)==0 { n=m; }
  match r.n(24){0=>a=p.len(),1=>b=q.len(),2=>a=p.len()+1,3=>b=q.len()+1+r.n(3),4=>a=usize::MAX-r.n(20),5=>b=usize::MAX-r.n(20),6=>{a=0;b=0},7=>{std::mem::swap(&mut a,&mut b)},8=>{m=p.len();n=q.len()},9=>{m=p.len().wrapping_sub(a);n=q.len().wrapping_sub(b)},_=>{}}
  let sl=r.p(&[0,1,2,l,l,l,l+1,l.saturating_sub(1),l+20,40,200]); let s=fill(sl,r);
  let w=r.p(&[0,0,1,2,3,l,l+1,l.wrapping_sub(1),usize::MAX,sl]); let t=r.p(&[0u32,1,3,u32::MAX]);
  if alias.is_some() { q=p[alias.unwrap().0..].to_vec(); }
  Case{p:p.into(),q:q.into(),alias,s:s.into(),a,b,m,n,w,t} }
type Out=Option<(Option<i128>,usize,u32)>;
fn run(v:u8,id:u32,c:&Case)->Out{ let q:&[u8]=match c.alias{Some((i,_))=>&c.p[i..],None=>&c.q}; let (mut w,mut t)=(c.w,c.t);
  match std::panic::catch_unwind(std::panic::AssertUnwindSafe(||call(v,id,&c.p,q,&c.s,c.a,c.b,c.m,c.n,&mut w,&mut t))){ Ok(None)=>None,Ok(Some(r))=>Some((Some(r),w,t)),Err(_)=>Some((None,w,t)) } }
fn text(id:u32,c:&Case)->String{ let j=|v:&[u8]|v.iter().map(|x|x.to_string()).collect::<Vec<_>>().join(","); format!("f{id} u8s:{} u8s:{} u8s:{} us:{} us:{} us:{} us:{} us:{} u32:{}",j(&c.p),j(&c.q),j(&c.s),c.a,c.b,c.m,c.n,c.w,c.t) }
fn show(o:&Out)->String{ match o{None=>"N".into(),Some((Some(r),w,t))=>format!("R {r} {w} {t}"),Some((None,w,t))=>format!("P {w} {t}")} }
fn main(){ std::panic::set_hook(Box::new(|_|{})); let a:Vec<String>=std::env::args().collect(); let (seed,cases,sample)=(a[1].parse::<u64>().unwrap(),a[2].parse::<usize>().unwrap(),a[3].parse::<usize>().unwrap());
  let (mut inp,mut exp)=(String::new(),String::new());
  for &id in IDS { let mut r=R(seed.wrapping_mul(0x9E3779B97F4A7C15)^((id as u64+1)*0x1234567_89ab)|1); for _ in 0..20 {r.n(2);} let (mut bad,mut pan,mut early)=(0usize,0usize,0usize);
    for k in 0..cases { let c=case(&mut r); let base=run(0,id,&c); let (cand,slow)=(run(1,id,&c),run(2,id,&c)); if base.is_none()&&cand.is_none() {break}
      pan+=matches!(slow,Some((None,..))) as usize; early+=matches!(slow,Some((Some(_),..))) as usize;
      if cand!=slow||base!=slow { bad+=1; if bad<=3 { println!("DIFF {} base {} cand {} source {}",text(id,&c),show(&base),show(&cand),show(&slow)); } }
      if k<sample { inp+=&text(id,&c); inp.push('\n'); exp+=&show(&cand); exp.push('\n'); } }
    println!("STAT f{id} bad {bad} panics {pan} returns {early}"); }
  if sample>0 { std::fs::write(&a[4],inp).unwrap(); std::fs::write(&a[5],exp).unwrap(); } }
'''
def harness(d,D,ids,rets):
    s='#![allow(warnings)]\n'; arms=''
    for k,v in enumerate(('base','cand','noskip')):
        s+=f'mod {v} {{\n'+''.join(f'pub mod {i} {{ {D[v][i]} }}\n' for i in ids if i in D[v])+'}\n'
        arms+=''.join(f'({k},{i[1:]})=>{v}::{i}::makoto_2rv_4main_{i}(p,q,s,a,b,m,n,w,t) as i128,\n' for i in ids if i in D[v])
    s+='const IDS:&[u32]=&['+','.join(i[1:] for i in ids)+'];\nfn call(c:u8,id:u32,p:&[u8],q:&[u8],s:&[u8],a:usize,b:usize,m:usize,n:usize,w:&mut usize,t:&mut u32)->Option<i128>{Some(match (c,id){\n'+arms+'_=>return None})}\n'+RS
    open(f'{d}/h.rs','w').write(s)
def one(out,seed,count,cases,st,sample=150,profiles=('release','debug')):
    d=f'{out}/s{seed}'; os.makedirs(d,exist_ok=True); src,meta=gen_r.module(seed,count)
    src,dropped=front(DRV('cand'),'02',src,f'{d}/x.mkt'); st['dropped']+=dropped
    for v in ('base','cand','noskip'): subprocess.run([DRV(v),'emit','02','release',f'{d}/x_{v}',f'{d}/x.mkt'],check=True)
    bad=0; C={v:open(f'{d}/x_{v}.c').read() for v in ('base','cand')}
    if C['base']!=C['cand']: print('C DIFFERS',d); st['C differs']+=1; bad=1
    st['C units identical']+=C['base']==C['cand']
    ids=[i for i in re.findall(r'pub fn (f\d+)\(',src)]; D={v:defs(f'{d}/x_{v}.rs') for v in ('base','cand','noskip')}
    if not D['base'].keys()==D['cand'].keys()==D['noskip'].keys(): print('DEFS DIFFER',d); st['defs differ']+=1; bad=1
    st['functions']+=len(ids); sk={v:{i for i in D[v] if 'let shared' in D[v][i]} for v in D}; assert not sk['noskip']
    if sk['base']!=sk['cand']: print('SKIPS DIFFER',d,sk['base']^sk['cand']); st['skips differ']+=1; bad=1
    for i in ids:
        k=meta[i]['kind']; st[f'{"skipped" if i in sk["cand"] else "not skipped"} {k if k.startswith("pos") else "near"}']+=1
        if i not in D['cand']: st['no inline form '+k]+=1
        if meta[i]['skip'] is False and i in sk['cand']: print('NEAR MISS SKIPPED',d,i,k); st['near miss skipped']+=1; bad=1
        if k.startswith('near') and i not in sk['cand'] and i in D['cand'] and D['cand'][i]!=D['base'][i]: print('NEAR TEXT CHANGED',d,i); bad=1
        if i not in sk['cand'] and i in D['cand'] and D['cand'][i]!=D['base'][i]: print('UNSKIPPED TEXT CHANGED',d,i); st['unskipped text changed']+=1; bad=1
    st['unskipped definitions identical to base']+=sum(D['cand'][i]==D['base'][i] for i in D['cand'] if i not in sk['cand'])
    run=[i for i in ids if i in D['cand']]; harness(d,D,run,meta); ps={}
    for pr,o in (('release',['-O']),('debug',['-Copt-level=1','-Cdebug-assertions=on','-Coverflow-checks=on'])):
        if pr in profiles: ps[pr]=subprocess.Popen(['rustc','--edition','2024']+o+['-Ccodegen-units=16',f'{d}/h.rs','-o',f'{d}/h_{pr}'],stderr=open(f'{d}/rustc_{pr}.log','w'))
    for pr,p in ps.items():
        if p.wait(): print('RUSTC FAIL',d,open(f'{d}/rustc_{pr}.log').read()[:1500]); st['rustc fail']+=1; return 1
        n=cases if pr=='release' else cases//4; sm=sample if pr=='release' else 0
        try: x=subprocess.run([f'{d}/h_{pr}',str(seed+(pr=='debug')*1000003),str(n),str(sm),f'{d}/in.txt',f'{d}/exp.txt'],capture_output=True,text=True,timeout=1500)
        except subprocess.TimeoutExpired: print('TIMEOUT',d,pr); st['timeout']+=1; return 1
        if x.returncode: print('RUN FAIL',d,pr,x.returncode,x.stderr[:500]); st['run fail']+=1; return 1
        for l in x.stdout.splitlines():
            if l.startswith('DIFF'): print(d,pr,l[:1500]); bad=1; st[f'DIFF {pr}']+=1
            else:
                _,i,_,b,_,pa,_,rt=l.split(); g='on skips' if i in sk['cand'] else 'without skip'; st[f'{pr} cases {g}']+=int(pa)+int(rt); st[f'{pr} panics {g}']+=int(pa)
                if int(b): st[f'BAD functions {pr}']+=1; print('BAD',d,pr,i,meta[i]['kind'],b); bad=1
    if 'release' in ps:
        subprocess.run([DRV('cand'),'interp','02',f'{d}/x.mkt',f'{d}/in.txt',f'{d}/interp.txt','30000'],check=True)
        for l,e,i in zip(open(f'{d}/in.txt').read().splitlines(),open(f'{d}/exp.txt').read().splitlines(),open(f'{d}/interp.txt').read().splitlines()):
            if i[0] in 'LI': st['interp limit']+=1; continue
            if i.startswith('F overflow') or (i[0]=='F' and 'overflow' in i): st['interp overflow (no reference)']+=1; continue
            if i.startswith('F shift') and re.match(r'(f\d+)',l).group(1) not in sk['cand']: st['interp shift fault outside a skip (release masks the count)']+=1; continue
            if i[0]=='F':
                st['interp faults '+i[2:]]+=1
                if e[0]!='P': print('INTERP FAULT, RUST RETURNS',d,l[:900],i,e); st['INTERP DIFF']+=1; bad=1
            else:
                st['interp returned']+=1
                if i.split()!=e.split(): print('INTERP DIFF',d,l[:900],i,'rust',e); st['INTERP DIFF']+=1; bad=1
    for f in ('h_release','h_debug'):
        if os.path.exists(f'{d}/{f}') and not bad: os.remove(f'{d}/{f}')
    return bad
if __name__=='__main__':
    out=os.path.abspath(sys.argv[1]); os.makedirs(out,exist_ok=True); st=collections.Counter(); bad=0
    for s in range(int(sys.argv[2]),int(sys.argv[3])): bad|=one(out,s,int(sys.argv[4]),int(sys.argv[5]),st,profiles=os.environ.get('PROFILES','release,debug').split(',')); json.dump(st,open(f'{out}/stats_{sys.argv[2]}.json','w'),indent=1,sort_keys=True); sys.stdout.flush()
    print(json.dumps(st,indent=1,sort_keys=True)); sys.exit(bad)
