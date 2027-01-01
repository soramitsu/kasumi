"""Random programs in and around the common-prefix shape (my own grammar).
Every function has one signature so a fixed C and Rust harness can drive it:
fn fK(p: &[u8], q: &[u8], a: usize, b: usize, m: usize, n: usize, c: u32, w: &mut usize, t: &mut usize, u: &mut u32) -> usize
"""
import random, sys, re
import os
NOBIG = os.environ.get('NOBIG')
NARROW = os.environ.get('NARROW')
ORDER = os.environ.get('ORDER')
def gen(rng, name, big):
    r = rng
    consts = r.random() < (0.8 if ORDER else 0.45)
    pick = r.choice
    two = r.random() < 0.45            # a second cursor for q
    cnt = r.random() < 0.35            # a decreasing count
    acc = r.random() < (0.05 if ORDER else 0.18)            # an extra counter
    ity = 'usize' if r.random() < 0.8 else 'u64'
    jty = 'usize' if r.random() < 0.7 else 'u64'
    if NARROW:
        ity = pick(['u32', 'u8', 'u16', 'u32', 'usize']); jty = pick(['u32', 'u8', 'u16', 'usize'])
    def asu(v, ty): return v if ty == 'usize' else f'({v} as usize)'
    def frm(v, ty): return v if ty == 'usize' else f'({v} as% {ty})' if NARROW else f'({v} as u64)'
    L = []
    i0 = pick(['0usize', '0usize', 'a', 'b', '1usize', 'm', 'a +% 1'])
    j0 = pick(['0usize', 'b', 'b', 'a', 'n', 'i +% b' if ity == 'usize' else 'b'])
    L.append(f'let mut i: {ity} = {frm(i0, ity)};')
    if two: L.append(f'let mut j: {jty} = {frm(j0, jty)};')
    if cnt: L.append(f'let mut l = {pick(["n","m","n","p.len()","m +% 1"])};')
    if acc: L.append(f'let mut k = {pick(["0usize","a","c"])}{"" if True else ""};'.replace('= c;', '= c;'))
    acc_ty = None
    if acc: acc_ty = 'u32' if L[-1].endswith('= c;') else 'usize'
    L.append(f'let lim = {pick(["m","n","p.len()","q.len()","if m < n { m } else { n }","m +% n","a +% m"])};')
    I = asu('i', ity); J = asu('j', jty) if two else I
    conds = []
    pool = [f'{I} < m', f'{I} < p.len()', f'm > {I}', f'{I} != m', f'{I} < lim', f'lim > {I}', f'!({I} >= n)',
            f'{I} != lim', f'{I} < (c as usize)', f'a +% {I} < p.len()', f'{I} +% 1 < m', f'{I} <= m', f'{I} < *w', f'*w > {I}', f'{I} < p.len() -% a',
            f'{I} +% b < q.len()', f'b +% {I} != q.len()', f'{I} *% 2 < m', f'm -% {I} > 0']
    if two: pool += [f'{J} < q.len()', f'{J} < n', f'{J} != n', f'n > {J}', f'{J} < b +% n', f'{J} < lim', f'{J} < q.len()', f'{I} < {J}', f'{I} +% {J} < lim']
    if cnt: pool += ['l > 0', 'l != 0', '0 < l', 'l > 0', '1 < l', 'l > *w']
    if big and NOBIG: pool += [f'({I} as u128) + (b as u128) < (n as u128)', f'({I} as u128) < (m as u128)']
    elif big: pool += [f'({I} as BigInt) < (n as BigInt) - (b as BigInt)', f'({I} as BigUint) + (b as BigUint) < (n as BigUint)', f'({I} as BigUint) < (m as BigUint)',
                     f'({I} as BigInt) - (a as BigInt) < (m as BigInt)', f'({I} as u128) + (b as u128) < (n as u128)', f'({I} as BigInt) != (n as BigInt) - (b as BigInt)',
                     f'({I} as BigUint) * (a as BigUint) < (n as BigUint)', f'({I} as BigUint) * 2BigUint < (n as BigUint)']
    for _ in range(pick([1,1,2,2,2,3])): conds.append(pick(pool))
    pidx = pick([I, I, f'a + {I}', f'a +% {I}', f'{I} + a', f'{I} +% 1', f'(c as usize) + {I}', f'{I} -% a', f'a + 2 + {I}'])
    qidx = pick([J, J, f'b + {J}', f'b +% {J}', f'{J} +% a', f'{J} -% b'])
    if cnt and r.random() < 0.25: pidx = pick(['n -% l', 'm -% l', 'p.len() -% l', 'a +% n -% l'])
    if cnt and r.random() < 0.15: qidx = pick(['n -% l', 'm -% l', 'b +% n -% l'])
    P = pick(['p', 'p', 'p', 'q']); Q = pick(['q', 'q', 'q', 'p'])
    cast = pick(['', '', '', ' as u32', ' as i32', ' as usize', ' as u16', ' as% i8', ' as i16'])
    pre = []
    named = r.random() < 0.6
    if named:
        pre += [f'let x = {P}[{pidx}]{cast};', f'let y = {Q}[{qidx}]{cast};']; X, Y = 'x', 'y'
    else: X, Y = f'{P}[{pidx}]', f'{Q}[{qidx}]'
    if r.random() < (0.02 if ORDER else 0.15): pre.append(f'let z = {pick(["p","q"])}[{pick([I, J, "0", f"{I} +% 1"])}];'); hasz = True
    else: hasz = False
    ret = lambda: pick(['0', '1', '2', '7', '1', '0', I, J, f'a +% {I}', f'{I} -% {J}', f'{I} +% 3', 'l' if cnt else I, 'm', '18446744073709551615', 'p.len()', (f'({X} as usize)' if named and 'i' not in cast else I),
                        ('(z as usize)' if hasz else '5')])
    pair = pick([['0','2'],['1','0'],['0','0'],['7','7'],['5','18446744073709551615'],['3','1']])
    def leave():
        if consts: return f'return {pick(pair)};' if r.random() < .9 else f'return {pair[0]};'
        k = r.random()
        if k < 0.68: return f'return {ret()};'
        if k < 0.78: return f'*w = {pick([I, J, "3"])}; return {ret()};'
        if k < 0.84: return f'*t = *t +% 1; return {ret()};'
        if k < 0.92: return f'*u = tick(u, c); return {ret()};' if False else f'let g = tick(u, c); return g +% {I};'
        return f'if c > 5 {{ return {ret()}; }} return {ret()};'
    brk = big and r.random() < 0.3
    if brk:
        ol = leave
        def leave(): return pick(['break;', ol(), '*t = 9; break;'])
    form = pick(['ne', 'ne', 'ne', 'lt', 'lt', 'le', 'elseeq', 'eqcont', 'head', 'cont' if big else 'ne', 'gt3', 'flag', 'cmp2'])
    if ORDER: form = pick(['lt', 'lt', 'gt3', 'le', 'eqcont', 'lt'])
    step = [f'i {pick(["+=", "+="])} 1;' if r.random() < .85 else f'i = i +% 1;']
    if two: step.append(pick(['j += 1;', 'j += 1;', 'j = j +% 1;', 'j += 1;', 'j += 2;', 'if c > 3 { j += 1; }']))
    if cnt: step.append(pick(['l -= 1;', 'l = l -% 1;', 'l -= 1;', 'l -= 1;', 'l = l -% 2;']))
    if acc: step.append(pick(['k += 1;', 'k = k +% 1;', 'k += 2;', 'k += 1;']))
    r.shuffle(step)
    early = []
    if r.random() < 0.08: early.append(pick([f'if {I} == n {{ return 11; }}', f'if {J} >= q.len() {{ return 12; }}', f'if {I} == lim {{ *t = 5; return 13; }}', f'if {I} > m {{ return 14; }}']))
    if big and r.random() < 0.05: early.append(f'if {I} == n {{ break; }}')
    body = []
    if form == 'ne': body = pre + [f'if {X} != {Y} {{ {leave()} }}'] + step
    elif form == 'lt':
        body = pre + [f'if {X} < {Y} {{ {leave()} }}', f'if {X} > {Y} {{ {leave()} }}'] + step
    elif form == 'gt3': body = pre + [f'if {Y} < {X} {{ {leave()} }}', f'if {Y} != {X} {{ {leave()} }}'] + step
    elif form == 'le': body = pre + [f'if {X} >= {Y} {{ if {X} != {Y} {{ {leave()} }} }} else {{ {leave()} }}'] + step
    elif form == 'elseeq': body = pre + [f'if {X} == {Y} {{ {" ".join(step)} }} else {{ {leave()} }}']
    elif form == 'eqcont': body = pre + [f'if {X} == {Y} {{ {" ".join(step)} }} else {{ if {X} < {Y} {{ {leave()} }} else {{ {leave()} }} }}']
    elif form == 'cont': body = pre + [f'if {X} == {Y} {{ {" ".join(step)} continue; }}', leave()]
    elif form == 'head':
        conds.append(f'{P}[{pidx}] == {Q}[{qidx}]'); body = step
    elif form == 'flag': body = pre + [f'let e = {X} == {Y};', f'if !e {{ {leave()} }}'] + step
    elif form == 'cmp2':
        body = pre + [f'if {X} != {Y} {{ let s = {pick(["p","q"])}[{pick([I, J, "0"])}]; if s < {pick(["p","q"])}[{pick([I, J, "1"])}] {{ {leave()} }} {leave()} }}'] + step
    if ORDER and r.random() < .8: early = []
    if early:
        body = early + body if r.random() < .6 else body + early
    if r.random() < 0.06: body.insert(r.randrange(len(body)+1), pick([f'*w = {I};', '*t = *t +% 1;', 'let g2 = tick(u, 1);', 'let dead = m +% n;']))
    if len(conds) > 1 and form != 'head': r.shuffle(conds)
    sep = ' && ' if r.random() < 0.95 else ' || '
    if form == 'head': sep = ' && '
    after = [f'*w = {I};', f'*t = {J if two else ("l" if cnt else I)};']
    if acc: after.append('*u = k;' if acc_ty == 'u32' else '*u = (k as% u32);')
    elif cnt: after.append('*u = (l as% u32);')
    if r.random() < 0.3: after = []
    fin = pick([I, f'{I} +% {J}', '1', 'l' if cnt else I, '42'])
    if r.random() < .4: after.append(f'if {I} < m {{ return 2; }}')
    dec = 'l' if cnt else 'm'
    head = f'pub fn {name}(p: &[u8], q: &[u8], a: usize, b: usize, m: usize, n: usize, c: u32, w: &mut usize, t: &mut usize, u: &mut u32) -> usize {{'
    return '\n    '.join([head] + L + [f'while {sep.join(conds)} decreases {dec} {{'] + ['    ' + s for s in body] + ['}'] + after + [fin]) + '\n}\n'
HELP = 'fn tick(u: &mut u32, c: u32) -> usize { *u = *u +% c; (*u as usize) }\n'
def module(seed, count, prof):
    r = random.Random(seed); out = [HELP]
    big = prof == '02'
    for k in range(count): out.append(gen(r, f'f{k}', big))
    if prof == '02': out.append('fn pad02(x: u128) -> u128 { x }\n')
    out.append('fn main() {}\n')
    return re.sub(r'\*([wtu])\b', r'\1', '\n'.join(out)).replace('tick(u,', 'tick(&mut u,')
if __name__ == '__main__':
    print(module(int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]))
