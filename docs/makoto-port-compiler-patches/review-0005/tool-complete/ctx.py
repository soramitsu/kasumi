import re,subprocess,sys
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; f=sys.argv[1]
x=subprocess.run([R+'/bin/drv-opt','emit','02','release',f[:-4],f],capture_output=True,text=True).stderr; s=open(f).read(); seen=set()
for m in re.finditer(r'code: "(\w+)", message: "(.*?)", span: Span \{ file: FileId\(0\), lo: (\d+), hi: (\d+)',x):
    lo,hi=int(m.group(3)),int(m.group(4)); fn=s.rfind('// ',0,lo); key=(m.group(1),m.group(2)[:50]);
    if key in seen: continue
    seen.add(key); a=s.rfind('\n',0,lo); print(m.group(1),m.group(2)[:140],'|',s[fn:fn+30].split('\n')[0],'|',s[a+1:s.find('\n',hi)][:200],'| at',s[lo:hi][:60])
print(x[:300] if not seen else '')
