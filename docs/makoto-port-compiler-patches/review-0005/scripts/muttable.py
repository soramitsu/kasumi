import json,glob,sys
W='/private/tmp/claude-501/s/929253801893/scratchpad/review0005/logs/'; R={}
for rnd,g in (('1','round1/mutants-*.jsonl'),('2','round2/mutants-9.jsonl'),('3','mutants-9.jsonl')):
    for f in sorted(glob.glob(W+g)):
        for l in open(f):
            r=json.loads(l); R[(r['name'].split()[0],rnd)]=r
print('| Mutant | Tests | `makoto-cgen` | `byte_order` | my programs |\n|---|---|---|---|---|')
for (t,rnd),r in sorted(R.items(),key=lambda x:(x[0][0]!='0005',x[0][0][0]!='T',x[0])):
    if t=='T15' and rnd!='3': continue
    c=f"{len(r['cgen'])} fail" if isinstance(r['cgen'],list) else ('pass' if r['cgen']==0 else r['cgen']); b='fail' if r['byte_order']=='FAILED' else 'pass' if r['byte_order']==0 else r['byte_order']; d=r['diff']; dd=f"{d['functions']} functions differ" if d['functions'] else ('no difference' if d['exit']==0 else 'other: '+','.join(d['other']))
    print(f"| {r['name']}{' (equivalent)' if r['want']=='E' or t=='E04' else ''} | {'0005' if rnd=='1' else '0005a'} | {c} | {b} | {dd} |")
