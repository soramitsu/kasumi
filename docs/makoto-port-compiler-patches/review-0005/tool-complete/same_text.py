"""Functions whose emitted text differs between the series and the third patch, over the modules of the earlier campaign."""
import glob,re,subprocess,sys,collections,os,tempfile
from concurrent.futures import ThreadPoolExecutor
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; st=collections.Counter()
def one(m):
    prof='01' if m.split('/')[-2].endswith('_01') else '02'; out=collections.Counter(); ex=[]
    with tempfile.TemporaryDirectory(dir=R+'/tmp') as t:
        for mode in ('release','checked'):
            b={}; rs={}
            for v in ('ser','ear'):
                if subprocess.run([f'{R}/target-drv-{v}/debug/drv','emit',prof,mode,f'{t}/{v}',m],capture_output=True).returncode: out['refused']+=1; return out,ex
                c=open(f'{t}/{v}.c').read(); b[v]={x.group(1):x.group(0) for x in re.finditer(r'\n(?:static )?[^\n;=]*?\b(\w+)\([^\n;]*\) ?\{\n.*?\n\}',c,re.S)}
                rs[v]={x.group(1):x.group(2) for x in re.finditer(r'//@ (\w+)\n(.*?)(?=//@ |\Z)',open(f'{t}/{v}.rs').read(),re.S)}
            for lang,d in (('C',b),('Rust',rs)):
                for k in d['ear'].keys()|d['ser'].keys():
                    x,y=d['ser'].get(k),d['ear'].get(k); skip=re.search(r'mk_\w+_bytes\(|let shared',(x or '')+(y or '')) is not None
                    w='same' if x==y else 'helper' if x is None or y is None else 'differs with a skip' if skip else 'DIFFERS WITHOUT A SKIP'
                    out[f'{lang} {mode} {w}']+=1
                    if w.startswith('DIFFERS') and len(ex)<2: ex.append((m,lang,mode,k,x[:600],y[:600]))
    return out,ex
os.makedirs(R+'/tmp',exist_ok=True)
ms=sorted(m for g in sys.argv[1:] for m in glob.glob(g)); shown=0
with ThreadPoolExecutor(8) as p:
    for o,ex in p.map(one,ms):
        st.update(o)
        for e in ex:
            if shown<3: shown+=1; print(*e,sep='\n')
print(len(ms),'modules'); print('\n'.join(f'{k}: {v}' for k,v in sorted(st.items())))
