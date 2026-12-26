import glob,json,collections,re,os
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005'
def tot(p):
    c=collections.Counter()
    for f in glob.glob(p): c.update({k:v for k,v in json.load(open(f)).items() if isinstance(v,(int,float))})
    return c
for old,new in (('runs_a02','rr_a02'),('runs_a01','rr_a01'),('runs_an','rr_an'),('runs_ao','rr_ao'),('runs_big','rr_big'),*[(f'runs_c0{p}_{k}',f'rr_c0{p}_{k}') for p in (1,2) for k in (0,1,2)],('runs_e_u8','rr_e_u8'),('runs_e_u8b','rr_e_u8b'),('runs_e_u64','rr_e_u64')):
    a,b=tot(f'{R}/{old}/stats*'),tot(f'{R}/{new}/stats*')
    same=diff=0
    for x in glob.glob(f'{R}/{new}/s*/x.mkt'):
        o=x.replace(new,old)
        if os.path.exists(o): same+=open(o).read()==open(x).read(); diff+=open(o).read()!=open(x).read()
    K=[k for k in ('functions','inputs','C skips','rust skips','mk_same_bytes(','mk_order_bytes(','mk_shared_bytes(','changed','changed search','changed filter','changed merge','changed plain','BAD functions','BAD BIG','BAD OTHER','sanitized inputs','rust *v. precedence (would not compile)') if a[k] or b[k]]
    print(f'{old} -> {new} (identical programs {same}, different {diff})'); print('   ',', '.join(f'{k} {a[k]}->{b[k]}' for k in K)); print('    failures:',{k:v for k,v in b.items() if 'fail' in k or 'len' in k or 'MISM' in k})
