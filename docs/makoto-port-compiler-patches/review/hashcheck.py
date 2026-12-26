import hashlib,re,sys,os
root,cmd,col=sys.argv[1:]; cur=None; ok=bad=0
for l in open(cmd):
    if re.match(r'^[\w./-]+$',l.strip()) and '/' in l and not l.startswith('#'): cur=l.strip()
    m=re.match(r'\s+(\w+)\s+([0-9a-f]{64}|-)\s*$',l)
    if m and m.group(1)==col:
        h=hashlib.sha256(open(f'{root}/{cur}','rb').read()).hexdigest() if os.path.exists(f'{root}/{cur}') else '-'
        ok+=h==m.group(2); bad+=h!=m.group(2)
        if h!=m.group(2): print('DIFF',cur)
print('match',ok,'differ',bad)
