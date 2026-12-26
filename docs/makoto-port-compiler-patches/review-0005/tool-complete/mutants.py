import subprocess,re
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'; S=R+'/src-mut/crates/makoto-cgen/src/'; O=R+'/src-ser/crates/makoto-cgen/src/'
M=[('no type rule','stream_prefix.rs','if fits { value } else { Value::Other }','let _ = fits; value'),
 ('no read guard in C','stream_prefix.rs','for (i, (read, step)) in plan.reads.iter().enumerate() {','for (i, (read, step)) in plan.reads.iter().take(0).enumerate() {'),
 ('no read guard in Rust','rust_inline.rs','for (i, (read, step)) in plan.reads.iter().enumerate() {','for (i, (read, step)) in plan.reads.iter().take(0).enumerate() {'),
 ('any read step','stream_prefix.rs','if step > 1 {','if step > 1 && false {'),
 ('unknown read accepted','stream_prefix.rs','None if self.exact() => return None,\n                        //','None if false => return None,\n                        //'),
 ('no fault test','stream_prefix.rs','if !self.open && self.faults(*op, lhs, rhs) {','if false && !self.open && self.faults(*op, lhs, rhs) {'),
 ('read at the difference returns early','stream_prefix.rs','                        _ => {\n                            self.effect();\n                        }','                        _ => {}'),
 ('reads one element short','stream_prefix.rs','read{i} <= {len} && shared <= {len} - read{i}','read{i} <= {len} && shared <= {len} - read{i} + 1'),
 ('fixed read may equal the length','rust_inline.rs','{start} < {len}.len()','{start} <= {len}.len()'),
 ('no parentheses','rust_inline.rs',"if value.starts_with('*') { format!(\"({value})\") } else { value }",'value'),
 ('aliased middle','cursor_bounds.rs','Term::Middle(of) => of.iter().all(|sum| unaliased(f, sum))','Term::Middle(_) => true'),
 ('aliased subscript','cursor_bounds.rs','.filter(|index| unaliased(func, index))',''),
 ('constant shift not tested','stream_prefix.rs','count.is_none_or(|(n, _)| !(0..bits).contains(&n))','count.is_none()'),
 ('signed overflow in a division','stream_prefix.rs','divisor.is_none_or(|(n, _)| n <= 0)','divisor.is_none_or(|(n, _)| n == 0)')]
for name,f,a,b in M:
    s=open(O+f).read(); assert s.count(a)>=1,(name,s.count(a)); open(S+f,'w').write(s.replace(a,b,1))
    x=subprocess.run(['cargo','test','--locked','--offline','-p','makoto-cgen','--lib','--','stream_prefix','cursor_bounds','rust_inline','plain_loops'],cwd=R+'/src-mut',capture_output=True,text=True,env={**__import__('os').environ,'CARGO_TARGET_DIR':R+'/target-mut'})
    t=x.stdout+x.stderr; fails=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M))); print(name,'| exit',x.returncode,'| failed',fails[:4],'| build error' if 'could not compile' in t else '',flush=True)
    open(S+f,'w').write(s)
