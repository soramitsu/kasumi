"""compiler-v6-table.py BEFORE.txt AFTER.txt: medians over the processes, before (v3) and after (v6). P-core rows where both have them.
A case is listed as slower if its ratio falls or its Makoto time rises by more than 2%."""
import re,sys
from pathlib import Path
from statistics import median,geometric_mean as gm
A,B=sys.argv[1:3]
def load(t,kind):
    o={}
    for f in [Path(t)]:
        for m in re.finditer(r'KERNEL (\S+) (.*)' if kind=='all' else r'CORE (\S+) core=P (.*)',f.read_text()):
            v={k:float(x) for k,x in re.findall(r'(\w+)=([-\d.naif]+)',m[2])}
            if kind!='all' and v.get('pairs',9)<5: continue
            o.setdefault(m[1],[]).append(tuple(v.get(k,float('nan')) for k in('cpu_ratio','cpu_makoto_ns','cpu_rust_ns','control_ratio')))
    return {k:([median(x[i] for x in v if x[i]==x[i]) if any(x[i]==x[i] for x in v) else float('nan') for i in range(4)],len(v)) for k,v in o.items()}
for kind in ('all','P'):
    a,b=load(A,kind),load(B,kind); names=[n for n in a if n in b]; print(f'\n## {"all pairs" if kind=="all" else "P cores"}: {len(names)} cases')
    print(f'{"case":40}{"ratio":>7}{"after":>7} {"ctl b":>6}{"ctl a":>6} {"Makoto ns":>11}{"after":>11}{"chg":>6} {"Rust ns":>11}{"after":>11}{"chg":>6}  n')
    slow=[]; groups={}
    for n in names:
        (x,i),(y,j)=a[n],b[n]; r=y[0]/x[0]; t=y[1]/x[1]
        flag=('RATIO ' if r<.98 else '')+('TIME' if t>1.02 else ''); slow+=[(n,r,t,y[2]/x[2])] if flag else []
        g=re.match(r'(request_keys|request_plan|request_c|request_query|request|word_c|word_key|word_lookup|word_classify|word_query|word|many|one|standing)',n)[1] if re.match(r'(request|word|many|one|standing)',n) else n.split('_')[0]
        groups.setdefault(g,[]).append((x[0],y[0],t))
        print(f'{n:40}{x[0]:7.3f}{y[0]:7.3f} {x[3]:6.3f}{y[3]:6.3f} {x[1]:11.2f}{y[1]:11.2f}{t:6.2f} {x[2]:11.2f}{y[2]:11.2f}{y[2]/x[2]:6.2f}  {i}/{j} {flag}')
    print('groups:'); [print(f'  {g:16}{len(v):3}  ratio {gm(z[0] for z in v):.3f} -> {gm(z[1] for z in v):.3f} (after {min(z[1] for z in v):.3f}-{max(z[1] for z in v):.3f})  Makoto time x{gm(z[2] for z in v):.3f}') for g,v in groups.items()]
    print('slower:',*[f'{n} ratio x{r:.3f} Makoto x{t:.3f} Rust x{u:.3f}' for n,r,t,u in slow],sep='\n  ')
