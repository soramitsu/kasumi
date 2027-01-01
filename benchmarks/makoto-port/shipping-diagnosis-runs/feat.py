#!/usr/bin/env python3
"""Find which explicit Clang target features stop LLVM from inlining C into rustc's apple-m1 functions."""
import re
import subprocess

D = "/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag/bc"
OPT = "/opt/homebrew/opt/llvm@22/bin/opt"
src = open(f"{D}/m1.ll").read()
features = re.search(r'"target-features"="([^"]*)"', src)[1].split(",")


def calls(keep):
    text = re.sub(r'"target-features"="[^"]*"', '"target-features"="%s"' % ",".join(keep), src)
    open(f"{D}/t.ll", "w").write(text)
    subprocess.run([OPT, "-O3", "-S", "-o", f"{D}/to.ll", f"{D}/t.ll"], check=True, stderr=subprocess.DEVNULL)
    return len(re.findall(r"call.*@tiny", open(f"{D}/to.ll").read()))


blocking = [f for f in features if calls([f])]
print(len(features), "features checked; blocking alone:", blocking)
print("calls with all others kept:", calls([f for f in features if f not in blocking]))
