import subprocess,re,os
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; S=R+'/src-mut3/crates/makoto-cgen/src/'; O=R+'/src-ear/crates/makoto-cgen/src/'
A='stream_prefix.rs'
M=[('unchanged',A,'fn ','fn '),
 ('always settled',A,'let settled = less.1\n','let settled = true || less.1\n'),
 ('never settled',A,'let settled = less.1\n','let settled = false && less.1\n'),
 ('settled ignores the limits',A,'.is_some_and(|(_, known)| known))','.is_none_or(|(_, known)| known || true))'),
 ('settled ignores what depends on a limit',A,'.is_some_and(|(_, known)| known))','.is_some())'),
 ('settled tries only equal bytes',A,'            [Ordering::Less, Ordering::Equal, Ordering::Greater]\n','            [Ordering::Equal]\n'),
 ('settled tries only unequal bytes',A,'            [Ordering::Less, Ordering::Equal, Ordering::Greater]\n','            [Ordering::Less, Ordering::Greater]\n'),
 ('settled with a loop in the body',A,'        && repeats(body, true)\n',''),
 ('settled with a loop or jump in the condition',A,'        && repeats(head, false)\n',''),
 ('first byte not moved back',A,'sum.constant = sum.constant.wrapping_sub(sum.step(&self.cursors));',''),
 ('C cursors one too far',A,'"skipped - 1"\n','"skipped"\n'),
 ('Rust cursors one too far','rust_inline.rs','if plan.settled { "skipped - 1" }','if plan.settled { "skipped" }')]
for name,f,a,b in M:
    s=open(O+f).read(); assert s.count(a)>=1,(name,s.count(a)); open(S+f,'w').write(s.replace(a,b,1))
    x=subprocess.run(['cargo','test','--locked','--offline','-p','makoto-cgen','--lib','--','stream_prefix','cursor_bounds','rust_inline','plain_loops'],cwd=R+'/src-mut3',capture_output=True,text=True,env={**os.environ,'CARGO_TARGET_DIR':R+'/target-mut3'})
    t=x.stdout+x.stderr; fails=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M))); print(name,re.findall(r'test result: [^;]*; [^;]*',t),'| exit',x.returncode,'| failed',[y.split('::')[-1] for y in fails[:5]],'| build error '+t[-600:] if 'could not compile' in t else '',flush=True)
    open(S+f,'w').write(s)
