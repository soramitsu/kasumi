import sys, collections, json
sys.path.insert(0,'/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005')
import fuzz_a, gen_a
src=open(sys.argv[1]).read(); prof=sys.argv[2]; count=int(sys.argv[3]); per=int(sys.argv[4]); out=sys.argv[5]
gen_a.module=lambda s,c,p: src
st=collections.Counter()
for seed in range(int(sys.argv[6]),int(sys.argv[7])): fuzz_a.run(seed,count,per,prof,out,st,True,'norust' not in sys.argv)
print(json.dumps(st,indent=1))
