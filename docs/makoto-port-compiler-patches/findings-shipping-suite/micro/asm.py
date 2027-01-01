import subprocess,re,struct
B={'ship':('../fullsuite/bin/ship',0x100252180,0x100252424),'est':('../fullsuite/bin/est',0x100549b30,0x100549ec8),'v1':('bin-v1',0x100265a28,0x100265ccc)}
out=[]; names=[]
def body(b,s,e,pre):
    t=subprocess.run(['xcrun','llvm-objdump','-d',f'--start-address={s:#x}',f'--stop-address={e:#x}',b],capture_output=True,text=True).stdout
    L=[]; page=None
    for l in t.split('\n'):
        m=re.match(r'^\s*([0-9a-f]+):\s+([0-9a-f]{8})\s+(\S+)\s*(.*)$',l)
        if not m: continue
        w,op,arg=m[2],m[3],m[4]
        if op=='adrp': r=arg.split(',')[0]; page=r; L.append(('adrp',r,w)); continue
        if op=='add' and page and arg.startswith(f'{page}, {page}, #'): L.append(('add',page,w)); page=None; continue
        L.append(('i',None,w))
    return L
for n,(b,s,e) in B.items():
    L=body(b,s,e,n)
    # which adrp pairs are the power table? those whose add is followed by madd within 1 instruction
    for shift in ((0,) if n!='ship' else (0,4,8,16,32,48)):
        f=f'{n}_{shift}'; names.append(f)
        o=[f'.p2align 14',f'.space {(s&0x3fff)+shift}, 0',f'.globl _asm_{f}',f'_asm_{f}:']
        for k,r,w in L:
            if k=='adrp': o.append(f'adrp {r}, _TABLE48@PAGE')
            elif k=='add': o.append(f'add {r}, {r}, _TABLE48@PAGEOFF')
            else: o.append(f'.inst 0x{w}')
        out+=o
    print(n,len(L),'adrp',sum(k=='adrp' for k,_,_ in L))
open('asm/src/f.s','w').write('.text\n'+'\n'.join(out)+'\n')
open('asm/names.txt','w').write(' '.join(names))
