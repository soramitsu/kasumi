import json,sys,re
p='/Users/mtakemiya/.claude/projects/-Users-mtakemiya-dev-makoto/fd97fc45-3169-402e-9389-85759994ffec/subagents/agent-a61115fe984ef34ae.jsonl'
k=0
for l in open(p):
    try: d=json.loads(l)
    except: continue
    c=d.get('message',{}).get('content')
    if isinstance(c,list):
        for b in c:
            if b.get('type')=='tool_use':
                s=b.get('input',{}).get('command','')
                if re.search(sys.argv[1],s) and 'jsonl' not in s:
                    k+=1; print('-----',k,len(s)); print(s[-int(sys.argv[2]):])
