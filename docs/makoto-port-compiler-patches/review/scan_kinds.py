import glob,re,collections,sys
c=collections.Counter(); K={'grouped compare':'different |=','direct return in it':'if (different) return','skip':'mk_shared_','byte scan':'mk_scan','while':'while (','counts/sums':'for (unsigned k = 0; k <','vector':'__attribute__((vector','break':'break;','goto mk_break':'goto mk_break','goto mk_continue':'goto mk_continue','guard else':'} else' }
for p in sys.argv[1:]:
    for b in open(p).read().split('\n}\n'):
        if 'mk_exit: ;' not in b: continue
        c['all']+=1
        for n,t in K.items(): c[n]+=t in b
print(dict(c))
