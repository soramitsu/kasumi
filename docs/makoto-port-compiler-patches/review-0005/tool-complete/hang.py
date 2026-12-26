import subprocess,sys,collections
d=sys.argv[1]; L=open(d+'/in_rs.txt').read().splitlines(); I=open(d+'/interp.txt').read().splitlines()
def ok(ls):
    open(d+'/one.in','w').write('\n'.join(ls)+'\n')
    try: subprocess.run([d+'/h_rs',d+'/one.in',d+'/one.out'],timeout=2.5,stderr=subprocess.DEVNULL); return True
    except subprocess.TimeoutExpired: return False
def find(a,b):
    if ok(L[a:b]): return []
    if b-a==1: return [a]
    m=(a+b)//2; x=find(a,m); return x if x else find(m,b)
F=[i for i,x in enumerate(I) if x[0]!="R" and L[i].split()[0]!="f0"]; print("only returned inputs finish:",ok([l for i,l in enumerate(L) if I[i][0]=="R"][:1500]),flush=True); L=[L[i] for i in F]; I=[I[i] for i in F]; k=find(0,len(L)); print(d.split('/')[-1],[(L[x].split()[0],I[x][:60]) for x in k])
if k: print(L[k[0]][-330:]); print(open(d+'/x.mkt').read().split('pub fn '+L[k[0]].split()[0]+'(')[1].split('\n}\n')[0][230:])
