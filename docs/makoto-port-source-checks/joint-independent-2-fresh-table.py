"""fresh-table.py SUMMARY : the fresh-key cases as tables. Each cell: CPU ratio, instruction ratio, s (slower), f (faster) or - (no direction)."""
import re, sys
d = {}
for l in open(sys.argv[1]):
    m = re.match(r'joint_(safe_)?fresh_(unbound|rust_binds|both_bind)_(\d+x\d+)_(\S+) cpu=(\S+) .* instructions=(\S+) .* (\S+)$', l)
    if m: d[bool(m[1]), m[2], m[4], m[3]] = f"{m[5]} ({m[6]}) {m[7][0]}"
sizes = ['3x2', '8x3', '32x7', '63x7']; cases = ['fresh_class', 'class_to_fresh', 'class', 'row', 'insert', 'new_row']
print('| Change | against | ' + ' | '.join(sizes) + ' |'); print('|---|---|' + '---|' * 4)
for c in cases:
    for safe, b, t in [(False, 'both_bind', "today's Rust, both bind"), (False, 'unbound', "today's Rust, neither binds"), (False, 'rust_binds', "today's Rust, only Rust binds (flatters the port)"), (True, 'both_bind', 'safe Rust, both bind'), (True, 'unbound', 'safe Rust, neither binds')]:
        print(f'| {c} | {t} | ' + ' | '.join(d.get((safe, b, c, s), 'unresolved') for s in sizes) + ' |')
