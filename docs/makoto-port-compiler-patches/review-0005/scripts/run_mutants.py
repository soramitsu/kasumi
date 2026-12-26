"""run_mutants.py [TAGS]: run each mutant of the tree mut0 through the tests of 0005 and through diff_r.py. MK_MUT selects the mutant. One JSON line each."""
import subprocess,re,os,sys,json,time,glob
H=os.path.dirname(os.path.abspath(__file__)); W=os.path.dirname(H); only=sys.argv[1:]; sys.path.insert(0,H); sys.argv=['x','0','1']
import mutants_0005 as m
from mutants_0005 import sh
def exe(log): return re.findall(r'Executable .*\((\S+)\)',open(log).read())
PARTS=os.environ.get('PARTS','cgen,byte_order,diff').split(',')
cg,=exe(f'{W}/logs/mut-build-cgen.log'); bo=[x for x in exe(f'{W}/logs/mut-build-kamotsu.log') if 'byte_order' in x][0] if 'byte_order' in PARTS else None
fails=lambda t:sorted({x.split('::')[-1] for x in re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M)})
os.makedirs(f'{W}/logs/mut',exist_ok=True); tmp=f'{W}/tmp-mut-{os.getpid()}'; os.makedirs(tmp); K,N=int(os.environ.get('K','0')),int(os.environ.get('N','1'))
for j,(tag,name,want) in enumerate([('none','0005 as submitted','pass')]+[(x[0].split()[0],x[0],x[4]) for x in m.M]):
    if only and tag not in only or j%N!=K: continue
    e={**os.environ,'MK_MUT':tag,'PROFILES':'release','TMPDIR':tmp,'XDG_CACHE_HOME':f'{W}/cache-mut0'}; r=dict(name=name,want=want); L=f'{W}/logs/mut/{tag}'
    b=lambda x:x if x.startswith('/') else f'{W}/mut0/{x}'
    if 'cgen' in PARTS:
     c,t,s=sh([b(cg),'ordered_ranges','stream_prefix::inline_rust','stream_prefix::equal_iterations','stream_prefix::a_loop_that'],f'{W}/mut0/crates/makoto-cgen',e,L+'_cgen.log'); r['cgen']=fails(t) or c; r['ran']=re.findall(r'(\d+) passed',t); r['cgen_s']=s
    if 'byte_order' in PARTS:
     c,t,s=sh([b(bo)],f'{W}/mut0/crates/kamotsu',e,L+'_byte_order.log'); r['byte_order']=('FAILED' if fails(t) else c); r['byte_order_s']=s
    if 'diff' in PARTS:
     out=f'{W}/mutout/{tag}'; c,t,s=sh([sys.executable,f'{H}/diff_r.py',out,'900','901','60','2000'],H,{**e,'DRV_cand':f'{W}/target-drv-mut0/debug/drv'},L+'_diff.log')
     r['diff']=dict(exit=c,functions=len(set(re.findall(r'^BAD \S+ \S+ (f\d+)',t,re.M))),kinds=sorted(set(re.findall(r'^BAD \S+ \S+ f\d+ (\S+)',t,re.M))),other=sorted(set(re.findall(r'^(RUSTC FAIL|TIMEOUT|RUN FAIL|C DIFFERS|NEAR|SKIPS|DEFS|INTERP FAULT|INTERP DIFF)',t,re.M)))); r['diff_s']=s; subprocess.run(['rm','-rf',out])
    print(json.dumps(r),flush=True)
