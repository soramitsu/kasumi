import re,subprocess,json
t=open('fixed/crates/makoto-cgen/src/emission_tests/cleared_inline.rs').read()
t=t[t.index('const FORMS'):t.index('/// The function and everything')]
forms=re.findall(r'\(\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)",?\s*\)',t,re.S)
def run(tool,fn):
    r=json.loads(subprocess.run([tool,'coremut','tmp/f.mkt',fn,'clear'],capture_output=True,text=True,check=True).stdout)['release']
    return {k.split('4main_')[1]:v for k,v in r['rust_inline'].items()}
n=0
for m,s in forms:
    open('tmp/f.mkt','w').write(s+' fn main() {}')
    for fn in re.findall(r'\bfn (\w+)',s):
        b,f=run('bin/drv-base',fn),run('bin/drv-fixed',fn); n+=1
        print(f"{m:34} mark {fn:10} base keeps {sorted(b)} {'(form text kept)' if any(m in v for v in b.values()) else ''} | 0007 keeps {sorted(f)}")
print(n,'markings')
