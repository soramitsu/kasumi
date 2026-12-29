"""cursor_bounds with scalars behind references that a C caller makes overlap elements of the written slice. usage: alias.py OUT s0 s1 count per"""
import random,re,subprocess,sys,os,json,collections
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; sys.path.insert(0,R)
from fuzz_a import front
import fuzz_c
VS=['base','opt','ser']; drv=lambda v:f'{R}/target-drv-{v}/debug/drv'
SIG='(x: &[usize], out: &mut [usize], rl: &usize, rs: &mut usize, n: usize, c: usize) -> usize'
def gen(r,k):
    pick=r.choice; lim=lambda:pick(['n','n','rl','rl','rs','x.len()','out.len()','lm']); pre=[f'let lm = {pick(["rl","n","rs"])};']
    wr=lambda v:pick([f'out[0] = {v};',f'if 1 < out.len() {{ out[1] = {v}; }}',f'rs = {v};',''])
    kind=pick(['search','search','filter','filter','filter','merge','refcur'])
    if kind=='search':
        lo=pick(['lo','lo','rl','rs']); hi=pick(['hi','hi','hi','rl','n']); pre+=['let mut lo = '+pick(['0usize','rl','rs'])+';',f'let mut hi = {lim()};','let mut z = 0usize;']
        idx=pick(['mid','mid','rl +% mid','mid +% rs','mid +% 1'])
        up='lo = mid + 1;' if lo=='lo' else ('rs = mid + 1;' if lo=='rs' else 'z = z +% 1;'); dn='hi = mid;' if hi=='hi' else 'z = z +% 3;'
        body=[f'let mid = {lo} + ({hi} - {lo}) / 2;',f'if z > 40 {{ return z; }}','z = z +% 1;',f'let v = {pick(["x","x","out"])}[{idx}];',f'if v < c {{ {up} }} else {{ {dn} }}',wr(pick(['v','mid','z']))]
        w=f'while {lo} < {hi} decreases n {{'; fin='lo +% hi *% 1000 +% z'
    elif kind in('filter','refcur'):
        cur='k' if kind=='filter' else 'rs'; pre+=['let mut i = '+pick(['0usize','0usize','rl'])+';','let mut k = '+pick(['0usize','rl','rs'])+';']
        idx=pick([cur,cur,f'rl +% {cur}',f'{cur} +% rl',f'{cur} +% n',f'lm +% {cur}'])
        body=['if i > 300 { return i; }',f'let v = x[{pick(["i","i","i +% rl"])}];',f'if v {pick(["<",">","!="])} c {{ out[{idx}] = {pick(["v","i","v +% i"])}; {cur} {pick(["+=","+="])} 1; }}',wr('v') if r.random()<.3 else '','i += 1;']
        w=f'while i < {lim()}{pick([""," && i < x.len()"," && i < rl"])} decreases n {{'; fin='i +% k *% 1000'
    else:
        pre+=['let mut i = 0usize; let mut j = 0usize; let mut k = '+pick(['0usize','rl','rs'])+';']; idx=pick(['k','rl +% k','k +% rs'])
        body=['if i +% j > 300 { return i; }','let v = x[i]; let u = x[j];',f'if v < u {{ out[{idx}] = v; k += 1; i += 1; }} else {{ out[{idx}] = u; k += 1; j += 1; }}']
        w=f'while i < {lim()} && j < {lim()} decreases n {{'; fin='i +% j *% 100 +% k *% 10000'
    return f'pub fn f{k}{SIG} {{\n    '+'\n    '.join(pre+[w]+['    '+b for b in body if b]+['}',fin])+'\n}\n'
H=r'''
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <setjmp.h>
#include <signal.h>
#include <sys/time.h>
#include LIBH
#define S makoto_2rv_slice_uint64_t
static sigjmp_buf env; static void on(int s) { siglongjmp(env, s); }
#include "calls.inc"
static uint64_t seed; static uint64_t next(void) { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; return seed; }
int main(int argc, char **argv) { int per = atoi(argv[1]); (void)argc; struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_handler = on; sa.sa_flags = SA_NODEFER; int q[] = { SIGSEGV, SIGBUS, SIGABRT, SIGTRAP, SIGILL, SIGFPE, SIGVTALRM }; for (int i = 0; i < 7; i++) sigaction(q[i], &sa, 0);
  for (int f = 0; f < COUNT; f++) { if (!table[f]) continue; for (int k = 0; k < per; k++) { seed = 88172645463325252ull + f * 7919ull + k * 104729ull; for (int i = 0; i < 6; i++) next();
    size_t nx = next() % 14, no = next() % 14; uint64_t *x = malloc(8 * (nx ? nx : 1)), *o = malloc(8 * (no ? no : 1)), a = next() % 15, b = next() % 15;
    for (size_t i = 0; i < nx; i++) x[i] = next() % 16 == 0 ? UINT64_MAX - next() % 3 : next() % 16; for (size_t i = 0; i < no; i++) o[i] = next() % 16;
    uint64_t *rl = &a, *rs = &b; if (no && next() % 4) rl = &o[next() % 3 % no]; if (no && next() % 2) rs = &o[next() % 3 % no];
    uint64_t n = next() % 4 ? nx : next() % 16, c = next() % 16; S sx = { x, nx }, so = { o, no };
    int sig = sigsetjmp(env, 1); uint64_t r = 0; if (!sig) { struct itimerval t = { .it_value = { .tv_usec = 20000 } }; setitimer(ITIMER_VIRTUAL, &t, 0); r = table[f](&sx, &so, rl, rs, n, c); }
    struct itimerval z = {0}; setitimer(ITIMER_VIRTUAL, &z, 0);
    printf("f%d %d S%d %llu %llu %llu", f, k, sig, (unsigned long long)r, (unsigned long long)a, (unsigned long long)b); for (size_t i = 0; i < no; i++) printf(" %llu", (unsigned long long)o[i]); puts(""); if (!getenv("KEEP")) { free(x); free(o); } } } }
'''
def main():
    out=sys.argv[1]; os.makedirs(out,exist_ok=True); st=collections.Counter()
    for s in range(int(sys.argv[2]),int(sys.argv[3])):
        d=f'{out}/s{s}'; os.makedirs(d,exist_ok=True); r=random.Random(s); count=int(sys.argv[4])
        src,dropped=front(drv('ser'),'01',''.join(gen(r,k) for k in range(count) if k not in (16,32,64,128))+'fn main() {}\n',f'{d}/x.mkt'); st['dropped']+=dropped
        fs={int(x) for x in re.findall(r'pub fn f(\d+)\(',src)}; st['functions']+=len(fs); fsrc={int(m.group(1)):m.group(0) for m in re.finditer(r'pub fn f(\d+)\(.*?\n\}\n',src,re.S)}
        open(f'{d}/calls.inc','w').write(f'#define COUNT {count}\nstatic uint64_t (*table[COUNT])(const S *, const S *, const uint64_t *, uint64_t *, uint64_t, uint64_t) = {{\n'+''.join(f'[{f}] = (void *)makoto_2rv_4main_f{f},\n' for f in sorted(fs))+'};\n'); open(f'{d}/h.c','w').write(H)
        O={}; B={}
        for v in VS:
            subprocess.run([drv(v),'emit','01','release',f'{d}/{v}',f'{d}/x.mkt'],check=True); B[v]=fuzz_c.bodies(open(f'{d}/{v}.c').read())
            for san in (False,True) if v!='base' else (False,):
                subprocess.run(['clang','-std=c11','-fwrapv','-fno-strict-aliasing','-w',f'-DLIBH="{v}.h"','-I',d,f'{d}/h.c',f'{d}/{v}.c','-o',f'{d}/h']+(['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all'] if san else ['-O2']),check=True)
                p=subprocess.run([f'{d}/h',sys.argv[5]],capture_output=True,text=True); L=p.stdout.splitlines()
                if san: st['sanitizer reports '+v]+=p.returncode!=0; st['sanitized inputs']+=len(L); (p.returncode and print('SAN',d,p.stderr[:900],L[-1:]))
                else: O[v]=L
        for v in VS[1:]:
            st[f'changed {v}']+=sum(B[v][f]!=B['base'][f] for f in fs); bad=collections.Counter()
            for a,b in zip(O['base'],O[v]):
                st[f'inputs {v}']+=1
                if a!=b and 'S26' not in (a.split()[2],b.split()[2]): st[f'WRONG {v}']+=1; bad[int(a.split()[0][1:])]+=1; open(f'{out}/bad_{v}.txt','a').write(f'{d} B {a}\n V {b}\n') if bad[int(a.split()[0][1:])]<3 else 0
            st[f'wrong functions {v}']+=len(bad)
            for f in bad: open(f'{out}/bad_{v}.txt','a').write(f'{d} f{f}\n{fsrc[f]}\n')
        st['changed by opt, not by ser']+=sum(B['opt'][f]!=B['base'][f]==B['ser'][f] for f in fs)
        json.dump(st,open(f'{out}/stats_{sys.argv[2]}.json','w'),indent=1)
    print(json.dumps(st,indent=1,sort_keys=True))
main()
