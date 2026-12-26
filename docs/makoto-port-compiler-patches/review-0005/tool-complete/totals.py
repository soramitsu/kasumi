import json,glob,collections,sys
R='/private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005/'
for d in sys.argv[1:]:
    c=collections.Counter()
    for f in glob.glob(R+d+'/stats*'): c.update({k:v for k,v in json.load(open(f)).items() if isinstance(v,(int,float))})
    print(d,{k:v for k,v in sorted(c.items()) if k in('functions','inputs','C settled','C skips','rust skips','C skips ear','C skips ser','C skips hd','rust skips ear','rust inputs','rust inputs ear','rust panics','rust panics ear','rust panics base','interp returned','inputs on skips ear','inputs on skips','checked bodies changed','checked faults','checked returns','sanitized inputs','C labelled first copies','timeouts','interp L') or 'BAD' in k or 'crash' in k or 'aborted' in k or 'FAIL' in k or 'fail' in k})
