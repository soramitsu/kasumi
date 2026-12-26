#!/usr/bin/env python3
"""fn.py BINARY SYMBOL|0xADDR: whole function, relative addresses."""
import subprocess,sys,re
od=subprocess.check_output(['xcrun','-f','llvm-objdump'],text=True).strip(); b,s=sys.argv[1:3]
if s.startswith('0x'):
    a=int(s,16); n=subprocess.check_output(['nm',b],text=True)
    s=next(l.split()[2] for l in n.splitlines() if l.startswith(f'{a:016x}'))
t=subprocess.check_output([od,'-d','--no-show-raw-insn','--no-leading-headers','--disassemble-symbols='+s,b],text=True).splitlines()
base=None
for l in t:
    m=re.match(r'([0-9a-f]+):\s+(.*)',l)
    if not m: continue
    a=int(m[1],16); base=base or a
    x=re.sub(r'\s*; =.*','',m[2]).replace('\t',' ')
    t2=re.search(r'0x([0-9a-f]{6,}) <([^+>]*)(\+0x[0-9a-f]+)?>',x)
    if t2:
        x=re.sub(r'0x[0-9a-f]{6,} <.*>', ('L%x'%(int(t2[1],16)-base)) if t2[2]==s else '<'+t2[2][:90]+(t2[3] or '')+'>',x)
    print('%4x: %s'%(a-base,x))
