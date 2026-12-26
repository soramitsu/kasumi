#!/usr/bin/env python3
"""loop.py BINARY SYMBOL: the timed loop only (between the two clock_gettime calls)."""
import subprocess,sys,re
od=subprocess.check_output(['xcrun','-f','llvm-objdump'],text=True).strip()
t=subprocess.check_output([od,'-d','--no-show-raw-insn','--no-leading-headers','--disassemble-symbols='+sys.argv[2],sys.argv[1]],text=True).splitlines()
t=[re.sub(r'<(_makoto|_kasumi|_memcmp|_bzero|_mem)(\w*)>.*',r'<\1\2>',l) if re.search(r'<(_makoto|_kasumi|_mem)',l) else re.sub(r'<.*?>|; =.*','',l) for l in t]
calls=[i for i,l in enumerate(t) if '\tbl\t' in l]
stub=[i for i in calls if i+2<len(t) and 'cbnz' in ''.join(t[i:i+3])]
a,b=(stub[0]+3,stub[1]) if len(stub)>1 else (0,len(t))
print('\n'.join(x.replace('     \t','  ').expandtabs(8) for x in t[a:b]))
