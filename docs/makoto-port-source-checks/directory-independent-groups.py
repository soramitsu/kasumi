import re,sys,math,subprocess,collections
for prof in ("shipping","established"):
    out=subprocess.run([sys.executable,sys.argv[1]+"/summarize.py","own",prof],capture_output=True,text=True).stdout
    g=collections.defaultdict(list)
    for l in out.splitlines():
        m=re.match(r"(\S+?)/(\S+)\s+rust\s+([\d.]+) makoto\s+([\d.]+) ratio ([\d.]+) .*R/R ([\d.]+) M/M ([\d.]+) l1/M ([\d.]+) l2/M ([\d.]+)",l)
        if m: g[m[1]].append([float(m[i]) for i in (5,6,7,8,9)])
    print(prof)
    for k,v in g.items():
        gm=[math.exp(sum(math.log(x[i]) for x in v)/len(v)) for i in range(5)]
        rng=[(min(x[i] for x in v),max(x[i] for x in v)) for i in (0,3,4)]
        print(f"| {k} | {gm[0]:.2f} ({rng[0][0]:.2f}-{rng[0][1]:.2f}) | {gm[3]:.2f} ({rng[1][0]:.2f}-{rng[1][1]:.2f}) | {gm[4]:.2f} ({rng[2][0]:.2f}-{rng[2][1]:.2f}) | {gm[1]:.3f} | {gm[2]:.3f} |")
