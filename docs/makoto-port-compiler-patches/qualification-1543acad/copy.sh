#!/bin/bash
# copy.sh: private copy of the live Kasumi tree, then a second and a third one as APFS clones of the first
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5; K=/Users/mtakemiya/dev/kasumi; cd $W || exit 1
echo "start $(date)"; rsync -a --exclude /target --exclude /.git --exclude /tmp --exclude __pycache__ $K/ kasumi-dry/ || exit 1; echo "copied $(date)"
(cd $K && find crates/*/makoto -type f ! -path '*__pycache__*' -print0 | sort -z | xargs -0 shasum -a 256) > logs/live-makoto-files.sha256; (cd kasumi-dry && shasum -a 256 -c ../logs/live-makoto-files.sha256 | grep -v ': OK$'); echo "$(wc -l < logs/live-makoto-files.sha256) Makoto files compared with the live tree $(date)"
python3 clone.py kasumi-dry kasumi-write && python3 clone.py kasumi-dry kasumi-v3 && echo "cloned $(date)"
