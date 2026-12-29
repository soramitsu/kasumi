import collections,json,gen_ret2,gen_h,fuzz_h
gen_h.module=lambda s,c: gen_ret2.module(gen_h.SIG); st=collections.Counter()
for s in (1,2): fuzz_h.run(s,0,150,fuzz_h.R+'/runs_ret2',st,['base','opt','afix'])
print(json.dumps(st,indent=1))
