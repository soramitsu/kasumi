"""Does the replacement in the two edited tests still switch the skip off? Same shapes, same replacement, but the body of the skip aborts."""
import re,subprocess,os
W='/private/tmp/claude-501/s/929253801893/scratchpad/review0005'; res={}
for v,anchor,rep in (('base','if shared != 0','if usize::MAX == 0 && shared != 0'),('cand','= ranges {','= ranges.filter(|_| usize::MAX == 0) {')):
    t=open(f'{W}/{v}/crates/makoto-cgen/src/emission_tests/stream_prefix.rs').read()
    c={n:re.search(r'const %s: &str = "([^"]*)"'%n,t).group(1) for n in ('ORDER','SHARED')}; P=t[t.index('const POSITIVE'):t.index('\n];',t.index('const POSITIVE'))]
    sh=[(n,c.get(b,b.strip('"'))) for n,h,b in re.findall(r'\(\s*"([^"]+)",\s*"([^"]+)",\s*(ORDER|SHARED|"[^"]*"),?\s*\)',P)]
    ref=[("a limit","usize","i < limit && i < a.len() && i < b.len()","a[i]"),("a longer limit","usize","i < limit +% 3 && i < a.len() && i < b.len()","a[i]"),("a scaled limit","usize","i < limit *% 2 && i < a.len() && i < b.len()","a[i]"),("a limit to subtract","usize","i < 9 -% limit && i < a.len() && i < b.len()","a[i]"),("a narrow limit","u32","i < (limit as usize) && i < a.len() && i < b.len()","a[i]"),("an offset","usize","i < b.len()","a[limit +% i]")]
    mods=''; table=''; k=0; skipped=[]
    srcs=[(n,f'pub fn shape(p: &[u8], a: usize, m: usize, b: usize, n: usize) -> usize {{\n{b}\n}}\nfn main() {{}}\n',0) for n,b in sh]+[(n,f'pub fn shape(a: &[u8], b: &[u8], limit: &mut {ty}) -> usize {{ let mut i = 0usize; while {h} decreases b.len() - i {{ if {l} != b[i] {{ return i; }} i += 1; }} limit = (i % 100) as {ty}; i + 100 }}\nfn main() {{}}\n',ty) for n,ty,h,l in ref]
    for n,src,ty in srcs:
        open(f'{W}/edits/s.mkt','w').write(src); subprocess.run([f'{W}/target-drv-{v}/debug/drv','emit','02','release',f'{W}/edits/s_{v}',f'{W}/edits/s.mkt'],check=True)
        rs=open(f'{W}/edits/s_{v}.rs').read()
        if '//@' not in rs: skipped.append(n); continue
        rs=rs.split('\n',1)[1]; assert rs.count(anchor)==1,(v,n,rs.count(anchor)); start=rs.index(anchor); body=rs.index('{\n',start)+2
        trap=rs[:body]+'super::enter();\n'+rs[body:]; slow=trap.replace(anchor,rep); assert slow!=trap
        mods+=f'mod f{k} {{ {trap} }}\nmod s{k} {{ {slow} }}\n'
        call=lambda m:(f'|d,a,m,b,n|{m}::makoto_2rv_4main_shape(d,a,m,b,n)' if ty==0 else f'|d,a,m,b,n|{{let mut l=n as {ty}; {m}::makoto_2rv_4main_shape(d,&d[..b.min(d.len())],&mut l)}}')
        table+=f'({n!r}, {call(f"f{k}")}, {call(f"s{k}")}),\n'.replace("'",'"'); k+=1
    open(f'{W}/edits/{v}.rs','w').write('#![allow(warnings)]\nuse std::cell::Cell; thread_local!{static N:Cell<u64>=Cell::new(0);} pub fn enter(){N.with(|n|n.set(n.get()+1))}\n'+mods+'''type F=fn(&[u8],usize,usize,usize,usize)->usize; fn main(){ std::panic::set_hook(Box::new(|_|{})); let t:&[(&str,F,F)]=&['''+table+'''];
 for (n,f,s) in t { let mut c=[0u64;2]; for (k,g) in [f,s].into_iter().enumerate(){ N.with(|n|n.set(0)); for l in 0..40usize { for a in 0..4 { for b in 0..12 { for cut in [0,9] { let d=vec![7u8;l]; let _=std::panic::catch_unwind(||g(&d,a,l.saturating_sub(a+cut),b,l.saturating_sub(b+cut))); } } } } c[k]=N.with(|n|n.get()); } println!("%s {n}: skip body entered {} times in the fast copy, {} in the slow copy",c[0],c[1]); assert!(c[0]>0&&c[1]==0); } }'''%v)
    subprocess.run(['rustc','--edition','2024','-O',f'{v}.rs','-o',v],check=True,cwd=f'{W}/edits'); print(subprocess.run([f'./{v}'],capture_output=True,text=True,cwd=f'{W}/edits').stdout); print(v,k,'shapes with inline Rust, without:',skipped)
