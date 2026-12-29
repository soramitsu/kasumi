"""Checked builds of the generated programs: base against optimized, with the fault message and the memory at the fault."""
import sys,re,subprocess,collections,os,json
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; sys.path.insert(0,R); import fuzz_c
def make(name):
    h=open(f'{R}/{name}').read()
    h=h.replace('static sigjmp_buf env;','static sigjmp_buf env; static char msg[4096]; static size_t msgn; _Noreturn void my_exit(int s) { siglongjmp(env, 1000 + s); }\nsize_t my_fwrite(const void *p, size_t a, size_t n, FILE *f) { (void)f; msgn = a * n < 4095 ? a * n : 4095; memcpy(msg, p, msgn); return n; }\nstatic uint64_t W, T; static uint32_t U;')
    h=h.replace('else fprintf(out, "S%d\\n", sig);','else { for (size_t i = 0; i < msgn; i++) if (msg[i] == 10) msg[i] = 32; fprintf(out, "C%d %.*s", sig, (int)msgn, msg); fprintf(out, " | %llu %llu %u |", (unsigned long long)W, (unsigned long long)T, U); for (int k = 0; k < na; k++) for (size_t i = 0; i < a[k].n; i++) fprintf(out, " %u", a[k].b ? a[k].b[i] : a[k].w[i]); fprintf(out, "\\n"); }')
    return h
HA=make('harness.c'); HE=make('harness_e.c').replace('a[k].b ? a[k].b[i] : a[k].w[i]','(unsigned)((ET *)a[k].b)[i]')
V=os.environ.get('OPTDRV','opt'); st=collections.Counter()
for d in sys.argv[2:]:
    prof=d[-2:]; t=open(f'{d}/table.inc').read(); bytes_=' u8s:' in open(f'{d}/in.txt').readline()
    t2=re.sub(r'uint64_t w = (.*?), t = (.*?), r = 0;',r'uint64_t r = 0; W = \1; T = \2;',t); t2=re.sub(r'uint64_t w = ([^,;]*), t = ([^,;]*); uint32_t u',r'W = \1; T = \2; uint32_t u',t2); t2=re.sub(r'uint32_t u = (.*?);',r'U = \1;',t2)
    t2=t2.replace('&w','&W').replace('&t)','&T)').replace('&t,','&T,').replace('&u)','&U)').replace('(unsigned long long)w','(unsigned long long)W').replace('(unsigned long long)t','(unsigned long long)T').replace(', u)',', U)').replace('(unsigned)u','(unsigned)U')
    open(f'{d}/table_ck.inc','w').write(t2); open(f'{d}/hck.c','w').write((HE if 'ST x' in t else HA).replace('"table.inc"','"table_ck.inc"'))
    res={}
    for v in ('base',V):
        subprocess.run([f'{R}/target-drv-{v}/debug/drv','emit',prof,'checked',f'{d}/ck_{v}',f'{d}/x.mkt'],check=True)
        fl=['clang','-std=c11','-O2','-fwrapv','-fno-strict-aliasing','-w']
        subprocess.run(fl+['-Dexit=my_exit','-Dfwrite=my_fwrite','-c',f'{d}/ck_{v}.c','-o',f'{d}/ck_{v}.o'],check=True)
        el=re.search(r'(u\d+)s:',open(f'{d}/in.txt').readline()).group(1); ct={'u8':'uint8_t','u32':'uint32_t','u64':'uint64_t'}[el]
        defs=[f'-DSLICE8=makoto_2rv_slice_{ct}',f'-DSLICE32=makoto_2rv_slice_{ct}','-DST=slice8',f'-DET={ct}'] if 'ST x' in t else ['-DSLICE8=makoto_2rv_slice_uint8_t'] if bytes_ else ['-DSLICE8=makoto_2rv_slice_uint32_t','-DSLICE32=makoto_2rv_slice_uint32_t']
        subprocess.run(fl+['-DTLIMIT=1500',f'-DLIBH="ck_{v}.h"',*defs,'-I',d,f'{d}/hck.c',f'{d}/ck_{v}.o','-o',f'{d}/ck_{v}'],check=True)
        subprocess.run([f'{d}/ck_{v}',f'{d}/in.txt',f'{d}/ck_{v}.txt']); res[v]=open(f'{d}/ck_{v}.txt').read().splitlines(); os.remove(f'{d}/ck_{v}'); os.remove(f'{d}/ck_{v}.o')
    I=open(f'{d}/interp.txt').read().splitlines(); L=open(f'{d}/in.txt').read().splitlines()
    b,o=(fuzz_c.bodies(open(f'{d}/ck_{v}.c').read()) for v in ('base',V)); ch={f for f in b if b[f]!=o.get(f)}
    st['functions']+=len(b); st['changed']+=len(ch); st['inputs']+=len(L); assert len(I)==len(L)==len(res['base'])==len(res[V]),(d,len(L),len(res['base']),len(res[V]))
    for l,i,x,y in zip(L,I,res['base'],res[V]):
        f=int(l.split()[0][1:]); st['on changed']+=f in ch
        st['kind '+i[:3].strip()+'/'+y[:5].split(' ')[0]]+=1
        if x!=y and 'T' not in (x,y): st['MISMATCH']+=1; print('MISMATCH',d,f,l[:200],'\n  I',i[:200],'\n  B',x[:300],'\n  O',y[:300])
        if i[0]=='R' and y!=i and y!='T': st['interp differs']+=1; print('INTERP',d,f,l[:200],'\n  I',i[:200],'\n  O',y[:300]) if st['interp differs']<4 else 0
    for x in ('ck_base.c',f'ck_{V}.c','ck_base.rs',f'ck_{V}.rs'): os.path.exists(f'{d}/{x}') and os.remove(f'{d}/{x}')
json.dump(st,open(sys.argv[1],'w'),indent=1); print(json.dumps(st,indent=1))
