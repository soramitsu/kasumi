"""two-binaries.py ASIS FRESH : the same changes of an owned table in two executables (other code around them, so other addresses)."""
import re, sys
r = [{m[1]: (float(m[2]), m[3]) for l in open(f + '/summary.txt') if (m := re.match(r'(\S+) cpu=([\d.]+) .* (\S+)$', l))} for f in sys.argv[1:3]]
print('| Change | ' + ' | '.join(['3x2', '8x3', '32x7', '63x7']) + ' |\n|---|---|---|---|---|')
for a, b in (('class', 'class'), ('row', 'row'), ('insert', 'insert'), ('new_last_row', 'new_row')):
    print(f'| {b} | ' + ' | '.join('{:.3f} / {:.3f}'.format(r[0][f'joint_update_batch_{s}_{a}'][0], r[1][f'joint_fresh_unbound_{s}_{b}'][0]) for s in ('3x2', '8x3', '32x7', '63x7')) + ' |')
