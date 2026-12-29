import subprocess,re,sys
def sizes(b):
    o=subprocess.run(['nm','-n',b],capture_output=True,text=True).stdout.splitlines()
    s=[(int(l.split()[0],16),l.split()[2]) for l in o if len(l.split())==3 and l.split()[1] in 'tT']
    d={}
    for (a,n),(b2,_) in zip(s,s[1:]):
        n=re.sub(r'Cs[0-9A-Za-z]+_','Cs_',n); n=re.sub(r'17h[0-9a-f]{16}E','',n); d[n]=d.get(n,0)+b2-a
    return d
a,b=sizes(sys.argv[1]),sizes(sys.argv[2])
diff=sorted(((a.get(k,0)-b.get(k,0),k,a.get(k,0),b.get(k,0)) for k in set(a)|set(b) if a.get(k,0)!=b.get(k,0)),key=lambda x:-abs(x[0]))
print(len(a),len(b),'differ',len(diff))
for d in diff[:28]: print(d[0],d[2],d[3],d[1][:150])
