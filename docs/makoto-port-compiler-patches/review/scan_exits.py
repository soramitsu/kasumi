"""Exits of emitted function bodies that own big-integer slots, by text of the return."""
import re,glob,collections
c=collections.Counter()
for v,m in (('base','release'),('opt','release'),('fix','release')):
    for path in glob.glob(f'runs_big/s*/x_{v}.c')+glob.glob(f'scan/{v}_*.c'):
        cur=None
        for line in open(path):
            if cur is None:
                if re.match(r'static .* mk_fn\d+\(.*\{$',line): cur=[]
                continue
            if line.startswith('}'):
                b=''.join(cur); cur=None
                if 'mk_exit: ;' not in b: c[v,'~ bodies without owned slots']+=1; continue
                c[v,'~ bodies with owned slots']+=1; before=b.split('mk_exit: ;')[0]
                for l in before.split('\n'):
                    if re.search(r'\breturn\b',l): c[v,'DIRECT '+re.sub(r'v\d+|\d+','N',l.strip())]+=1
                    if re.search(r'\bexit\(|abort\(',l): c[v,'fault exit']+=1
                for n in ('mk_shared_bytes(','mk_same_bytes(','mk_order_bytes(','different |=','word_hit','delimiter','partial_sum','matches','goto mk_break','goto mk_continue'):
                    if n in before: c[v,'  contains '+n]+=1
            else: cur.append(line)
for k,n in sorted(c.items()): print(f'{n:6}',*k)
