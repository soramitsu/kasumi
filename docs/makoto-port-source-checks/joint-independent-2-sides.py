"""sides.py : nanoseconds of both sides for the change of a published table, as-is harness against the placed one."""
import re, glob
P='/Users/mtakemiya/dev/kasumi/target/makoto-port/m61check2/raw/'
rx=r'CORE %s core=P pairs=(\d+) cpu_makoto_ns=([\d.]+) cpu_rust_ns=([\d.]+) cpu_ratio=([\d.]+)'
med=lambda v:sorted(v)[len(v)//2]
for size in ('3x2','8x3','32x7','63x7'):
    for c in ('class','row','insert','new_class','new_last_row'):
        a=[re.search(rx%f'joint_update_published_{size}_{c}',open(f).read()) for f in sorted(glob.glob(P+'asis-ship/bench_makoto_joint_updates-*.txt'))]
        s=[re.search(rx%f'joint_safe_update_published_{size}_{c}',open(f).read()) for f in sorted(glob.glob(P+'asis-ship/bench_makoto_joint_updates-*.txt'))]
        b=[re.search(rx%f'joint_placed_{size}_{c}_place{q}',open(f).read()) for f in sorted(glob.glob(P+'placed-ship/bench*.txt')) for q in range(6)]
        t=lambda l,i:[float(m[i]) for m in l if m]
        print(f'{size:5}{c:13} as is: port '+' '.join(f'{x:.0f}' for x in t(a,2))+' | rust '+' '.join(f'{x:.0f}' for x in t(a,3))+f' || placed: port {min(t(b,2)):.0f}..{med(t(b,2)):.0f}..{max(t(b,2)):.0f}  rust {min(t(b,3)):.0f}..{med(t(b,3)):.0f}..{max(t(b,3)):.0f} || safe: port {med(t(s,2)):.0f} safe {med(t(s,3)):.0f}')
