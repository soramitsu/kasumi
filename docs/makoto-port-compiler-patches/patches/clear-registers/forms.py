import re,subprocess,json,sys
t=open('fixed/crates/makoto-cgen/src/emission_tests/cleared_inline.rs').read()
t=t[t.index('const FORMS'):t.index('/// The function and everything')]
forms=re.findall(r'\(\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)",?\s*\)',t,re.S)
print(len(forms))
for m,s in forms:
    open('tmp/f.mkt','w').write(s+' fn main() {}')
    r=subprocess.run(['bin/drv-base','emit','tmp/f.mkt'],capture_output=True,text=True)
    if r.returncode: print('FRONT',m,r.stderr[:200]); continue
    inl=json.loads(r.stdout)['release'].get('rust_inline',{})
    ok=any(m in v for v in inl.values())
    if not ok: print('MISSING',m); print('\n'.join(inl.values())[:900])
