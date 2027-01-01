cd /private/tmp/claude-501/s/929253801893/scratchpad/compiler5/tool0005
python3 - <<'P'
import glob,json
for f in sorted(glob.glob('runs_nr/stats*')+glob.glob('runs_nc/stats*')+glob.glob('rr_*/stats*')+glob.glob('runs_hn/stats*')+glob.glob('rr2_*/stats*')):
    d=json.load(open(f)); print(f,{k:v for k,v in d.items() if ('BAD' in k and 'opt' not in k) or 'fail' in k.lower() or 'WRONG' in k or 'LEAK' in k or 'DIFF' in k or k in('functions','inputs','C skips','C skips opt','C skips ser','changed')})
P
cat logs/tests.log 2>/dev/null; for l in logs/rr_*.log logs/n_*.log logs/hand_n.log; do grep -l "BAD\|FAIL\|LEN\|Traceback" $l; done; uptime
