import subprocess,sys,os,collections
sys.path.insert(0,'/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'); os.environ.update(GEN='gen_w',VS='base,ser,ear',MODE='rust')
import fuzz_n
D=os.getcwd(); real=fuzz_n.rustdefs
def attempt(tag,vs,only=None):
    d=f'{D}/sp_{tag}'; os.makedirs(d,exist_ok=True)
    for v in vs: subprocess.run(['cp',f'{D}/x_{v}.rs',d])
    fuzz_n.rustdefs=(lambda p:{k:x for k,x in real(p).items() if k in only}) if only else real
    fuzz_n.rust(d,collections.Counter(),vs); p=subprocess.run(['rustc','--edition','2021','-O','x_h.rs','-o','h_rs'],cwd=d,capture_output=True,text=True); return p.returncode,p.stderr[:300]
for v in ('base','ser','ear'): print(v,attempt(v,[v]),flush=True)
fs=sorted(real(f'{D}/x_ear.rs'))
for v in sys.argv[1:]:
    s=fs
    while len(s)>1:
        h=s[:len(s)//2]; s=h if attempt('b',[v],h)[0] else s[len(s)//2:]
    print(v,'one function',s,attempt('b',[v],s),flush=True)
