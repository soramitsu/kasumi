"""mutants_0005.py WORKER WORKERS [NAMES]: mutate patch 0005 in a private copy (../mut{WORKER}), then run
 1. the makoto-cgen unit tests that touch the skip, 2. kamotsu byte_order and byte_loops, 3. diff_r.py with a driver built on the mutant.
Each mutant prints one JSON line. Expected: K = must be killed, E = argued equivalent (same results, maybe other speed)."""
import subprocess,re,os,sys,json,time
H=os.path.dirname(os.path.abspath(__file__)); W=os.path.dirname(H)
I,F='rust_inline.rs','stream_first.rs.txt'
M=[('T01 high word shifted by 56',F,'<< 64','<< 56','K'),
 ('T02 high half shifted by 24',F,'<< 32','<< 24','K'),
 ('T03 8 to 15 bytes: last word is the first word again',F,'(s.first_chunk(), s.last_chunk()) {\n            return u128::from(u64','(s.first_chunk(), s.first_chunk()) {\n            return u128::from(u64','K'),
 ('T04 4 to 7 bytes: last word is the first word again',F,'(s.first_chunk(), s.last_chunk()) {\n            return u128::from(u32','(s.first_chunk(), s.first_chunk()) {\n            return u128::from(u32','K'),
 ('T05 8 to 15 bytes little endian',F,'u64::from_be_bytes(*x)','u64::from_le_bytes(*x)','K'),
 ('T06 8 to 15 bytes, last word little endian',F,'u64::from_be_bytes(*y)','u64::from_le_bytes(*y)','K'),
 ('T07 4 to 7 bytes little endian',F,'u32::from_be_bytes(*x)','u32::from_le_bytes(*x)','K'),
 ('T08 16 bytes little endian',F,'(u128::from_be_bytes(*x), u128::from_be_bytes(*y)','(u128::from_le_bytes(*x), u128::from_le_bytes(*y)','K'),
 ('T09 3 bytes: the middle byte not read',F,'s[n / 2]','s[0]','K'),
 ('T10 2 and 3 bytes: the last byte not read',F,'s[n - 1]','s[n / 2]','K'),
 ('T11 an empty range panics',F,'        if n == 0 { return 0; }\n','','K'),
 ('T12 later bytes swapped',F,'u128::from_be_bytes(*y), a, b)','u128::from_be_bytes(*y), b, a)','K'),
 ('T13 short ranges swapped',F,'(short(a), short(b)','(short(b), short(a)','K'),
 ('T14 no path for 16 bytes and more',F,'if let (Some((x, a)), Some((y, b))) = (a.split_first_chunk(), b.split_first_chunk()) {','if let (true, Some((x, a)), Some((y, b))) = (a.len() == 16, a.split_first_chunk(), b.split_first_chunk()) {','K'),
 ('T15 the first 16 bytes compared with themselves',F,'return (u128::from_be_bytes(*x), u128::from_be_bytes(*y), a, b);','let _: &[u8; 16] = y; return (u128::from_be_bytes(*x), u128::from_be_bytes(*x), a, b);','K'),
 ('T16 later bytes forgotten',F,'u128::from_be_bytes(*y), a, b)','u128::from_be_bytes(*y), &[], &[])','K'),
 ('T17 17 bytes and more: 15 bytes in the first number',F,'return (u128::from_be_bytes(*x), u128::from_be_bytes(*y), a, b);','return (u128::from_be_bytes(*x) >> 8, u128::from_be_bytes(*y) >> 8, a, b);','K'),
 ('T18 a short range compared twice',F,'&[], &[])','a, b)','E'),
 ('T19 8 bytes in the first number',F,'return (u128::from_be_bytes(*x), u128::from_be_bytes(*y), a, b);','return (u128::from(u64::from_be_bytes(*x)), u128::from(u64::from_be_bytes(*y)), a, b);','E'),
 ('E01 the start one too low',I,'.get({start}..)','.get(({start}).saturating_sub(1)..)','K'),
 ('E02 the last byte not compared',I,'s.get(..shared)','s.get(..shared.saturating_sub(1))','K'),
 ('E03 a long range clamped to its slice',I,'s.get(..shared)','s.get(..shared.min(s.len()))','K'),
 ('E04 the start clamped to the slice',I,'{bytes}.get({start}..)','{bytes}.get(({start}).min({bytes}.len())..)','E'),
 ('E05 no upper bound',I,'.and_then(|s| s.get(..shared))','','K'),
 ('E06 the guards of the other reads dropped',I,'if guards.is_empty() {','if true || guards.is_empty() {','K'),
 ('E07 one guard of the other reads suffices',I,'guards.join(" && ")','guards.join(" || ")','K'),
 ('E08 the first stream compared with itself',I,'{both} }} else','{both} }} else','X'),
 ('E09 the streams swapped',I,'ranges[0], ranges[1]);','ranges[1], ranges[0]);','K'),
 ('E10 equality ignores later bytes',I,'if x != y || (!a.is_empty() && a != b)','if x != y','K'),
 ('E11 equality compares later bytes only if there are none',I,'(!a.is_empty() && a != b)','(a.is_empty() && a != b)','K'),
 ('E12 equality ignores the first bytes',I,'if x != y || (!a.is_empty() && a != b)','if !a.is_empty() && a != b','K'),
 ('E13 equality needs both to differ',I,'if x != y || (!a','if x != y && (!a','K'),
 ('E14 the order of the first bytes reversed',I,'return if x < y','return if x > y','K'),
 ('E15 only a larger left number returns',I,'"if x != y {{ return if x < y','"if x > y {{ return if x < y','K'),
 ('E16 later bytes ordered only if there are none',I,'out.begin("if !a.is_empty()")','out.begin("if a.is_empty()")','K'),
 ('E17 the order of later bytes reversed',I,'let order = a.cmp(b);','let order = b.cmp(a);','K'),
 ('E18 later bytes only return a smaller left range',I,'if order.is_ne()','if order.is_lt()','K'),
 ('E19 an order emitted as an equality',I,'if less == greater {','if less == greater || true {','K'),
 ('E20 the first stream compared with itself',I,'ranges[0], ranges[1]);','ranges[0], ranges[0]);','K'),
 ('E21 a fixed read may be at the length',I,'{start} < {len}.len()','{start} <= {len}.len()','K'),
 ('E22 a moving read may leave its slice by one',I,'shared <= {len}.len() - read{i}"','shared <= {len}.len() - read{i} + 1"','K'),
 ('E23 a position returned with no difference',I,'if skipped < shared','if skipped <= shared','K'),
 ('E24 x <= y after x != y',I,'return if x < y','return if x <= y','E'),
 ('E25 an empty range is not entered (the old guard)',I,'let mut guards = Vec::new();','let mut guards = vec!["shared != 0".to_owned()];','E'),
 ('E26 order.is_le() after is_ne()',I,'if order.is_lt()','if order.is_le()','E'),
 ('E28 one byte too many',I,'s.get(..shared)','s.get(..shared.wrapping_add(1))','K'),
 ('E29 a long range clamped for positions and resumed loops only',I,'ranges.push(format!("{bytes}.get({start}..).and_then(|s| s.get(..shared))"));','let end = if matches!(plan.exit, Exit::Constants(_)) { "shared" } else { "shared.min(s.len())" };\n            ranges.push(format!("{bytes}.get({start}..).and_then(|s| s.get(..{end}))"));','K'),
 ('E31 only the first guard of the other reads tested',I,'guards.join(" && ")','guards[0]','K'),
 ('E32 a failed guard skips without a comparison',I,'else {{ None }};"','else {{ Some((&[][..], &[][..])) }};"','K'),
 ('E33 the first bytes compared as signed numbers',I,'return if x < y','return if (x as i128) < (y as i128)','K'),
 ('E27 the ranges tested before the other reads',I,'if {} {{ {both} }} else {{ None }};", guards.join(" && "))','{both}.filter(|_| {});", guards.join(" && "))','E')]
M=[m for m in M if m[4]!='X']
def sh(cmd,cwd,env,log,timeout=5400):
    t=time.time()
    with open(log,'w') as f:
        try: c=subprocess.run(cmd,cwd=cwd,env=env,stdout=f,stderr=subprocess.STDOUT,timeout=timeout).returncode
        except subprocess.TimeoutExpired: c='timeout'
    return c,open(log,errors='replace').read(),round(time.time()-t)
def main():
    k,n=int(sys.argv[1]),int(sys.argv[2]); only=sys.argv[3:]; T=f'{W}/mut{k}'; S=f'{T}/crates/makoto-cgen/src/'; O=f'{W}/cand/crates/makoto-cgen/src/'
    env={**os.environ,'CARGO_TARGET_DIR':f'{W}/target-mut{k}','XDG_CACHE_HOME':f'{W}/cache-mut{k}','TMPDIR':f'{W}/tmp-mut{k}'}
    for x in (env['XDG_CACHE_HOME'],env['TMPDIR'],f'{W}/logs/mut'): os.makedirs(x,exist_ok=True)
    todo=[m for i,m in enumerate(M) if (any(m[0].startswith(o) for o in only) if only else i%n==k)]
    for name,f,a,b,want in todo:
        s=open(O+f).read(); assert s.count(a)==1,(name,s.count(a)); open(S+f,'w').write(s.replace(a,b)); tag=name.split()[0]; r=dict(name=name,want=want); L=f'{W}/logs/mut/{tag}'
        c,t,sec=sh(['cargo','test','--locked','--offline','-p','makoto-cgen','--lib','--','ordered_ranges','stream_prefix','rust_inline','cursor_bounds','plain_loops'],T,env,L+'_cgen.log'); fails=sorted({x.split('::')[-1] for x in re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M)}); r['cgen']='build error' if 'could not compile' in t else fails or c; r['cgen_s']=sec
        c,t,sec=sh(['cargo','test','--locked','--offline','-p','kamotsu','--test','byte_order','--test','byte_loops','--no-fail-fast'],T,env,L+'_kamotsu.log'); fails=sorted({x.split('::')[-1] for x in re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M)}); r['kamotsu']='build error' if 'could not compile' in t else fails or c; r['kamotsu_s']=sec
        os.makedirs(f'{W}/drv-mut{k}',exist_ok=True); subprocess.run(['cp','-R',f'{W}/tool/drv/src',f'{W}/tool/drv/Cargo.lock',f'{W}/drv-mut{k}/'],check=True)
        open(f'{W}/drv-mut{k}/Cargo.toml','w').write(open(f'{W}/tool/drv/Cargo.toml.in').read().replace('../src-ear',T))
        c,t,sec=sh(['cargo','build','--offline'],f'{W}/drv-mut{k}',{**env,'CARGO_TARGET_DIR':f'{W}/target-drv-mut{k}'},L+'_drv.log')
        if c: r['diff']='driver build error'
        else:
            out=f'{W}/mutout/{tag}'; c,t,sec=sh([sys.executable,f'{H}/diff_r.py',out,'900','902','60','3000'],H,{**env,'DRV_cand':f'{W}/target-drv-mut{k}/debug/drv'},L+'_diff.log')
            kinds=sorted(set(re.findall(r'^(DIFF|INTERP DIFF|INTERP FAULT|RUSTC FAIL|TIMEOUT|RUN FAIL|C DIFFERS|NEAR|SKIPS|DEFS)',re.sub(r'^/\S+ (release|debug) DIFF','DIFF',t,flags=re.M),re.M))); badf=len(set(re.findall(r'^BAD (\S+) \S+ (f\d+)',t,re.M))); r['diff']=dict(exit=c,kinds=kinds,functions=badf); r['diff_s']=sec; subprocess.run(['rm','-rf',out])
        print(json.dumps(r),flush=True); open(S+f,'w').write(s)
if __name__=='__main__': main()
