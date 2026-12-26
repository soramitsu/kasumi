"""schemata.py: put every mutant of mutants_0005.py into the one tree ../mut0. MK_MUT=<tag> selects one at run time; unset is 0005 as submitted."""
import re,os,sys
H=os.path.dirname(os.path.abspath(__file__)); W=os.path.dirname(H); sys.path.insert(0,H); sys.argv=['x','0','1']
import mutants_0005 as m
O=f'{W}/cand/crates/makoto-cgen/src/'; S=f'{W}/mut0/crates/makoto-cgen/src/'
s=open(O+m.I).read(); t=open(O+m.F).read(); a=s.index('    fn skip_common_prefix('); b=s.index('    fn block(&mut self'); fn=s[a:b]
copies=''; arms=''; tarms=''; inc='include_str!("stream_first.rs.txt")'; assert fn.count(inc)==1
for name,f,x,y,want in m.M:
    tag=name.split()[0]
    if f==m.F:
        assert t.count(x)==1,name; open(S+f'stream_first_{tag}.rs.txt','w').write(t.replace(x,y)); tarms+=f'        Ok("{tag}") => include_str!("stream_first_{tag}.rs.txt"),\n'
    else:
        assert s.count(x)==1 and fn.count(x)==1,(name,s.count(x),fn.count(x)); copies+=fn.replace(x,y).replace('fn skip_common_prefix(',f'fn skip_common_prefix_{tag}(').replace(inc,'first_template()'); arms+=f'                            Ok("{tag}") => self.skip_common_prefix_{tag}(out, &plan)?,\n'
call='self.skip_common_prefix(out, &plan)?;'; assert s.count(call)==1
s=s.replace(fn,fn.replace(inc,'first_template()')+copies).replace(call,'match std::env::var("MK_MUT").as_deref() {\n'+arms+'                            _ => self.skip_common_prefix(out, &plan)?,\n                        }')
s='#![allow(non_snake_case, clippy::all)]\n'+s if False else s.replace('/// A dereference binds less tightly','fn first_template() -> &\'static str {\n    match std::env::var("MK_MUT").as_deref() {\n'+tarms+'        _ => include_str!("stream_first.rs.txt"),\n    }\n}\n/// A dereference binds less tightly',1)
s=s.replace('impl Body<\'_> {','#[allow(non_snake_case)]\nimpl Body<\'_> {',1); open(S+m.I,'w').write(s); print(len(m.M),'mutants in one tree')
