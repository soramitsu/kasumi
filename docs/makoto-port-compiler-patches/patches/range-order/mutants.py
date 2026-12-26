# run.py SET: apply each mutant to the copied tree and run byte_order. A mutant must fail it.
import subprocess,sys,shutil,os,re,time
S='/private/tmp/claude-501/s/487294313792/scratchpad/cgen'; M=S+'/mutr'; TREE=S+'/snap/'+sys.argv[2]; SRC=TREE+'/crates/makoto-cgen/src/'; DST=M+'/tree/crates/makoto-cgen/src/'
shutil.copy(TREE+'/crates/kamotsu/tests/byte_order.rs',M+'/tests/byte_order.rs')
H,C,R='stream_prefix.h','stream_prefix.rs','rust_inline.rs'; ONE='return memcmp(a, b, n);'
SETS={'c':[
 ('none',None,'',''),
 ('ranges exchanged',H,ONE,'return memcmp(b, a, n);'),
 ('stops at a zero byte',H,ONE,'return strncmp((const char *)a, (const char *)b, n);'),
 ('signed bytes',H,ONE,'for (uint64_t i = 0; i < n; i++) if (a[i] != b[i]) return (int8_t)a[i] < (int8_t)b[i] ? -1 : 1; return 0;'),
 ('last byte ignored',H,ONE,'return memcmp(a, b, n - 1);'),
 ('one byte more',H,ONE,'return memcmp(a, b, n + 1);'),
 ('at most 32 bytes',H,ONE,'return memcmp(a, b, n < 32 ? n : 32);'),
 ('results exchanged',C,'return order < 0 ? {less} : {greater};','return order < 0 ? {greater} : {less};'),
 ('any difference is less',C,'return order < 0 ? {less} : {greater};','return {less};'),
 ('no range check',C,'if !plan.within(stream) {','if false && !plan.within(stream) {'),
 ('range one byte too long',C,'{name} <= {len} && shared <= {len} - {name}','{name} <= {len} && shared <= {len} + 1 - {name}'),
 ('a zero length compared',C,'let mut guards = vec!["shared".to_owned()];','let mut guards = vec!["1".to_owned()];'),
]}
try: exec(open(M+'/rust_set.py').read())
except FileNotFoundError: pass
env=dict(os.environ,CARGO_TARGET_DIR=S+'/target-mutr',TMPDIR=S+'/tmp')
for name,f,a,b in [m for m in SETS[sys.argv[1]] if any(w in m[0] for w in os.environ.get('ONLY','').split('|'))]:
    for x in (H,C,R)+tuple(p for p in os.listdir(SRC) if p.endswith('.rs.txt')):
        t=open(SRC+x).read()
        if x==f: assert t.count(a)==1,(name,t.count(a)); t=t.replace(a,b)
        if not os.path.exists(DST+x) or open(DST+x).read()!=t: open(DST+x,'w').write(t)
    s=time.time(); r=subprocess.run(['cargo','test','--offline','--test','byte_order'],cwd=M,env=env,capture_output=True,text=True); o=r.stdout+r.stderr
    if 'could not compile' in o: print(f'{name}: DOES NOT COMPILE',re.findall(r'error.*',o)[:3]); continue
    why=re.search(r"panicked at .*?\n(.*?)(?:, ranges|\n)",o,re.S); left=re.search(r'left: .*\n.*right: .*',o)
    print(f"{name}: {'passes' if r.returncode==0 else 'FAILS'} ({time.time()-s:.0f} s)",(why[1][:60]+' '+(' '.join(left[0].split()) if left else '')) if why else '',flush=True)
