import re
t=open('/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005/mutants.py').read()
t=t.replace("for name,f,a,b in M:","""K=('no read guard in C','reads one element short','constant shift not tested','signed overflow in a division')
M=[('unchanged','stream_prefix.rs','fn ','fn ')]+[m for m in M if m[0] in K]+[('C fixed read may equal the length','stream_prefix.rs','{start} < {len}','{start} <= {len}'),('C one read too few guarded','stream_prefix.rs','for (i, (read, step)) in plan.reads.iter().enumerate() {','for (i, (read, step)) in plan.reads.iter().enumerate().skip(1) {')]
for name,f,a,b in M:""",1).replace("'stream_prefix','cursor_bounds','rust_inline','plain_loops'","'stream_prefix','cursor_bounds','rust_inline','plain_loops','extra_reads'")
t=t.replace("print(name,","print(name,re.findall(r'test result: [^;]*; [^;]*',t),")
exec(t)
