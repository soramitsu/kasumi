"""Loops that the landed compiler rewrites and the series does not: does each have one of the stated reasons?"""
import re,sys,collections
OKOP={'n / 3','n % 7','m >> 3','m << 5','h / 3','o % 5','g / 3','(k / 2) % 5','g << 2','0i64 -% h','!m','m &  n','(m as% u8) / 7','g >> 31','k >> 7','k << 7','h >> 63','h << 1','(m as BigInt) / 3BigInt','(m as BigUint) + (n as BigUint)'}
I=r'(?:i|\(i as usize\))'; J=r'(?:j|\(j as usize\))'; F=r"(?:a|b|w|k|rl|\(v as usize\)|\(e as usize\)|\(k as usize\)|\(g as usize\)|\(t as% usize\)|\d+)"
c=collections.Counter()
for path in sys.argv[1:]:
    for t in open(path).read().split('==== ')[1:]:
        c['refused']+=1; w=t[t.index('while '):]; cond=re.search(r'while (.*?) decreases',w).group(1); why=[]
        if 'Big' in cond: why.append('exact limit')
        for x in re.findall(r'let (?:d\d+|q8) = (.*?);',w):
            if x not in OKOP: why.append('op')
        for x in re.findall(r'let z\d+ = [\w.]+\[(.*?)\];',w):
            if re.fullmatch(rf'(?:{F} \+% )?(?:{I}|{J})(?: -% {F}| \+% {F})?|{F}(?: \+% \d+| -% \d+)?|n -% l|p\.len\(\) -% l',x): continue
            why.append('subscript')
        c[tuple(sorted(set(why))) or 'NO REASON']+=1
        if not why: print(t[:1500]); print('-----')
print(dict(c))
