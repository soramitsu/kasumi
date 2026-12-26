"""Every goto to the shared exit in emitted bodies: is a result assigned just before it?"""
import re,glob,sys,collections
c=collections.Counter()
for path in sys.argv[1:]:
    for body in open(path).read().split('\n}\n'):
        if 'mk_exit: ;' not in body: continue
        unit='mk_unit mk_result' in body; c['bodies']+=1
        c['declared once at the top']+=len(re.findall(r'mk_result = \{0\};',body))==1
        L=[l.strip() for l in body.split('\n')]
        for i,l in enumerate(L):
            if 'goto mk_exit;' not in l: continue
            if i+1<len(L) and L[i+1]=='mk_exit: ;': c['final goto before the label']+=1; continue
            prev=' '.join(L[max(0,i-6):i+1])
            c['with mk_result assigned' if 'mk_result = ' in prev else 'WITHOUT an assignment']+=1
        head=body.split('mk_exit: ;')[0]; c['return before the exit']+=len(re.findall(r'\breturn\b',head)); c['released after the label']+=body.split('mk_exit: ;')[1].count('mk_big_release')
print(dict(c))
