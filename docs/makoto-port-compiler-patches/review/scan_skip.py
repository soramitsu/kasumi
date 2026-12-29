import re,collections,sys
c=collections.Counter()
for p in sys.argv[1:]:
    for b in open(p).read().split('\n}\n'):
        owned='mk_exit: ;' in b; L=b.split('\n')
        for k,l in enumerate(L):
            m=re.search(r'mk_(shared|same|order)_bytes\(',l)
            if m and not l.startswith('static'):
                c['owned slots' if owned else 'no owned slots',m.group(0)]+=1
                if owned:
                    e=next((j for j in range(k,len(L)) if re.match(r'\s*(for \(;;\)|while)',L[j])),len(L)); c['owned: return or goto between skip and loop']+=any(re.search(r'\breturn\b|goto',x) for x in L[k:e])
print(dict(c))
