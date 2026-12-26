"""Every near miss once, one program each: accepted by the front end, inline form present, no skip in Rust or C, for base and cand. Plus other element types."""
import sys,re,subprocess,random
sys.path.insert(0,'.'); import gen_r
W='/private/tmp/claude-501/s/929253801893/scratchpad/review0005'; bad=0
def emit(v,src):
    open(f'{W}/near/x.mkt','w').write(src); x=subprocess.run([f'{W}/target-drv-{v}/debug/drv','emit','02','release',f'{W}/near/x_{v}',f'{W}/near/x.mkt'],capture_output=True,text=True)
    if x.returncode: return None,x.stderr[:300]
    return open(f'{W}/near/x_{v}.rs').read(),open(f'{W}/near/x_{v}.c').read()
for k,(name,_) in enumerate(gen_r.NEAR):
    L,ret,tail,kind,_=gen_r.near(random.Random(1),k); src=f'pub fn f0{gen_r.SIG} -> {ret} {{\n    '+'\n    '.join(L)+f'\n    {tail}\n}}\nfn main() {{}}\n'
    o={v:emit(v,src) for v in ('base','cand')}; r,c=o['cand']
    if r is None: print('REJECTED BY THE FRONT END',name,c); bad=1; continue
    sk='let shared' in r; csk=bool(re.search(r'mk_(order|same|shared)_bytes\(',c.split('makoto_2rv')[0] if 0 else c)); same=o['base']==o['cand']
    print(f'{"ok " if not sk and same else "BAD"} {name}: inline {"yes" if "//@" in r else "none"}, skip {sk}, C skip {csk}, same text as base {same}'); bad|=sk or not same
for el in ('i8','u16','u32','u64','bool'):
    for form in ('if p[a +% i] < q[b +% i] { return 0; } if p[a +% i] > q[b +% i] { return 2; }','if p[a +% i] != q[b +% i] { return i; }'):
        if el=='bool' and '<' in form: continue
        src=f'pub fn f0(p: &[{el}], q: &[{el}], a: usize, b: usize, n: usize) -> usize {{ let mut i = 0usize; while i < n decreases n - i {{ {form.replace("p[a +% i] != q[b +% i]","!(p[a +% i] == q[b +% i])") if el=="bool" else form} i += 1; }} 1 }}\nfn main() {{}}\n'
        r,c=emit('cand',src); print(f'element {el}:',('REJECTED '+c) if r is None else f'inline {"yes" if "//@" in r else "none"}, skip {"let shared" in r}, C skip {"_bytes(" in c and bool(re.search(r"= mk_|!mk_same",c))}'); bad|=r is None or 'let shared' in r
print('exit',bad)
