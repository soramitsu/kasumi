import re
TY=[('bool','true','false','false','(z as usize)'),('u8','200','3','0','(z as usize)'),('i32','-5','7','-2147483648','((z as i64) +% 9) as% usize'),('i64','-1','-9223372036854775808','4','(z as% usize)'),('u32','4294967295','0','1','(z as usize)'),
 ('u64','18446744073709551615','1','2','(z as usize)'),('Dir','Dir::Up','Dir::Down','Dir::Flat','match z { Dir::Up => 11, Dir::Down => 12, Dir::Flat => 13 }'),('()','()','()','()','{ let q9 = z; 5 }'),
 ('u128','340282366920938463463374607431768211455','1','7','(z as% usize)'),('BigUint','5BigUint','340282366920938463463374607431768211456BigUint','0BigUint','((z % 1000003BigUint) as usize)'),('BigInt','-5BigInt','3BigInt','0BigInt','((z + 10BigInt) as usize)'),
 ('Option<u8>','None','Some(3)','Some(9)','match z { None => 100, Some(k) => (k as usize) }'),('(u8, usize)','(1, 2)','(3, i)','(5, 6)','((z.0 as usize) *% 1000 +% z.1)'),('[u8; 2]','[1, 2]','[3, 4]','[5, 6]','((z[0] as usize) *% 1000 +% (z[1] as usize))'),
 ('Pt','Pt { x: 1, y: 2 }','Pt { x: 3, y: 4 }','Pt { x: 9, y: 9 }','((z.x as usize) *% 1000 +% (z.y as usize))')]
def inner(j,t,a,b,c):
    f=lambda n,el,body:f'fn {n}{j}(x: &[{el}], y: &[{el}]) -> {t} {{\n    let mut i = 0usize;\n    while i < x.len() && i < y.len() decreases x.len() - i {{ {body} i += 1; }}\n    {c}\n}}\n'
    ne=f'if x[i] != y[i] {{ return {a}; }}'; o=f'if x[i] < y[i] {{ return {a}; }} if x[i] > y[i] {{ return {b}; }}'
    g=f'fn grp{j}(x: &[u32], y: &[u32]) -> {t} {{\n    if x.len() != y.len() {{ return {c}; }}\n    let mut i = 0usize;\n    while i < x.len() decreases x.len() - i {{ {ne} i += 1; }}\n    {b.replace("(3, i)","(3, 1)")}\n}}\n'
    return f('same','u8',ne)+f('ord','u8',o)+f('word','u32',ne)+f('wordo','u32',o)+g
def module(sig,big=True):
    out=['enum Dir { Up, Down, Flat }\nstruct Pt { x: u8, y: u16 }\n']; k=0
    for j,(t,a,b,c,conv) in enumerate(TY):
        if not big and j>7: continue
        out.append(inner(j,t,a,b,c))
        for fn,args in (('same','&p, &q'),('ord','&p, &q'),('word','&x, &y'),('wordo','&x, &y'),('grp','&x, &y')):
            if not big and '&x' in args: continue
            while k in (16,32,64,128): k+=1
            out.append(f'pub fn f{k}{sig} {{\n    let z = {fn}{j}({args});\n    {conv}\n}}\n'); k+=1
    return '\n'.join(out)+'\nfn main() {}\n'
