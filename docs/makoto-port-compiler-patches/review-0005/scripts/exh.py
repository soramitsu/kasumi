"""Exhaustive small domains: every start, limit and content for buffers of 0 to 4 bytes; every placement of ranges of 14 to 18 bytes
near the end of the buffer with every single difference. base, cand and the source loop (noskip) must agree on results and panics."""
import subprocess,re,os
W='/private/tmp/claude-501/s/929253801893/scratchpad/review0005'; SIG='(p: &[u8], q: &[u8], a: usize, b: usize, m: usize, n: usize, w: &mut usize) -> usize'
O='if p[a +% i] < q[b +% i] { return 0; } if p[a +% i] > q[b +% i] { return 2; }'; I='let mut i = 0usize;'
S={'order':f'{I} while i < m && i < n decreases m {{ {O} i += 1; }} w = i; 1',
 'equal':f'{I} while i < n decreases n {{ if p[a +% i] != q[b +% i] {{ return 7; }} i += 1; }} w = i; 1',
 'position':f'{I} while i < m && i < n decreases m {{ if p[a +% i] != q[b +% i] {{ return i; }} i += 1; }} w = i; i +% 1000',
 'position, one limit not ordered':f'{I} while i != n decreases n {{ if p[a +% i] != q[b +% i] {{ return i; }} i += 1; }} w = i; i +% 1000',
 'position, falling counter':'let mut x = a; let mut y = b; let mut l = n; while l > 0 decreases l { if p[x] != q[y] { return l; } x += 1; y += 1; l -= 1; } w = x; y +% 1000',
 'position, one stream within its limit':f'{I} while i < p.len() && i < n decreases n {{ if p[i] != q[b +% i] {{ return i; }} i += 1; }} w = i; i +% 1000',
 'position, both streams within':f'{I} while i < p.len() && i < q.len() decreases p.len() {{ if p[i] != q[i] {{ return i; }} i += 1; }} w = i; i +% 1000',
 'position, starts within':'let mut x = a; let mut y = b; while x < p.len() && y < q.len() decreases p.len() { if p[x] != q[y] { return x; } x += 1; y += 1; } w = x; y +% 1000',
 'position, a moving read':f'{I} while i < n decreases n {{ let z = q[m +% i]; if p[a +% i] != q[b +% i] {{ return i; }} i += 1; }} w = i; i +% 1000',
 'order, a fixed read':f'{I} while i < n decreases n {{ let z = q[m]; {O} i += 1; }} w = i; 1',
 'resume':f'{I} while i < m && i < n decreases m {{ if p[a +% i] != q[b +% i] {{ w = i; return 3; }} i += 1; }} w = i; 1',
 'order, limit after the comparison':f'{I} while i < m decreases m {{ {O} i += 1; if !(i < n) {{ return 9; }} }} w = i; 1',
 'position, limit reference':f'{I} while i < w && i < n decreases n {{ if p[a +% i] != q[b +% i] {{ return i; }} i += 1; }} i +% 1000'}
names=list(S); src='\n'.join(f'pub fn f{k}{SIG} {{ {S[n]} }}' for k,n in enumerate(names))+'\nfn main() {}\n'; open('x.mkt','w').write(src); mods=''; arms=''
for k,v in enumerate(('base','cand','noskip')):
    subprocess.run([f'{W}/target-drv-{v}/debug/drv','emit','02','release',f'x_{v}','x.mkt'],check=True); D=dict(re.findall(r'//@ makoto_2rv_4main_(f\d+)\n(.*?)(?=//@ |\Z)',open(f'x_{v}.rs').read(),re.S)); assert len(D)==len(S)
    print(v,'without a skip:',[names[i] for i in range(len(S)) if 'let shared' not in D[f'f{i}']]); mods+=f'mod {v} {{\n'+''.join(f'pub mod {i} {{ {x} }}\n' for i,x in D.items())+'}\n'
    arms+='['+','.join(f'{v}::f{i}::makoto_2rv_4main_f{i} as F' for i in range(len(S)))+'],\n'
open('x.rs','w').write('#![allow(warnings)]\n'+mods+f'type F=fn(&[u8],&[u8],usize,usize,usize,usize,&mut usize)->usize; static T:[[F;{len(S)}];3]=[{arms}];\nstatic N:[&str;{len(S)}]={names!r};\n'.replace("'",'"')+r'''
fn run(f:F,p:&[u8],q:&[u8],a:usize,b:usize,m:usize,n:usize)->(Option<usize>,usize){ let mut w=m; let r=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||f(p,q,a,b,m,n,&mut w))).ok(); (r,w) }
fn main(){ std::panic::set_hook(Box::new(|_|{})); let mx=usize::MAX; let (mut tot,mut pan)=(0u64,0u64); let only:Option<usize>=std::env::args().nth(1).map(|x|x.parse().unwrap());
 for k in 0..N.len() { if only.is_some_and(|o|o!=k) {continue} let mut c=0u64; let mut pc=0u64;
  let mut chk=|p:&[u8],q:&[u8],a,b,m,n|{ let s=run(T[2][k],p,q,a,b,m,n); for v in 0..2 { let g=run(T[v][k],p,q,a,b,m,n); assert!(g==s,"{} version {v}: {p:?} {q:?} {a} {b} {m} {n}: {g:?}, source {s:?}",N[k]); } c+=1; pc+=s.0.is_none() as u64; };
  // the same buffer twice, all contents over two bytes, all starts and limits
  let vals=[0usize,1,2,3,4,5,mx-1,mx];
  for l in 0..=4usize { for bits in 0..(1u32<<l) { let p:Vec<u8>=(0..l).map(|i|if bits>>i&1==1 {0x80} else {0x7f}).collect(); for a in vals { for b in vals { for m in vals { for n in vals { chk(&p,&p,a,b,m,n); } } } } } }
  // 14 to 18 bytes, ending 1 past, at, or 1 or 2 before the end of the buffer, every single difference in both directions
  for r in 14..=18usize { for ta in 0..=3usize { for tb in 0..=3usize { for pa in [0usize,1] { for d in 0..=r { for up in [false,true] {
     let mut p=vec![0x7fu8;(pa+r+ta).saturating_sub(1)]; let mut q=vec![0x7fu8;(r+tb).saturating_sub(1)]; if d<r { if up { if pa+d<p.len() {p[pa+d]=0x80} } else if d<q.len() {q[d]=0x80} if d+1<r { if up { if d+1<q.len(){q[d+1]=0xff} } else if pa+d+1<p.len(){p[pa+d+1]=0xff} } }
     for m in [r,r-1,r+1] { for n in [r,r+1] { chk(&p,&q,pa,0,m,n); } } } } } } } }
  println!("{}: {c} inputs agree, {pc} of them panic",N[k]); tot+=c; pan+=pc; }
 println!("total {tot} inputs, {pan} panics"); }
''')
subprocess.run(['rustc','--edition','2024','-O','-Cdebug-assertions=on','-Coverflow-checks=on','x.rs','-o','x'],check=True)
