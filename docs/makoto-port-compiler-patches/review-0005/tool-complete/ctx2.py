import subprocess,re,collections,sys
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; f=sys.argv[1]
s=open(f).read(); x=subprocess.run([R+'/bin/drv-opt','emit',sys.argv[2],'release',f[:-4],f],capture_output=True,text=True).stderr
c=collections.Counter(); ex={}
for m in re.finditer(r'code: "(\w+)", message: "(.*?)", span: Span \{ file: FileId\(0\), lo: (\d+), hi: (\d+)',x):
    k=m.group(1)+' '+re.sub(r'`[^`]*`','_',m.group(2))[:90]; c[k]+=1; lo,hi=int(m.group(3)),int(m.group(4)); ex.setdefault(k,s[s.rfind('\n',0,lo)+1:s.find('\n',hi)].strip()[:160]+' @ '+s[lo:hi][:40])
for k,v in c.most_common(25): print(v,k,'|',ex[k])
print(x[:300] if not c else '')
