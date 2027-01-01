# Writes private copies of the shipping test binary in which the range query
# closures select other implementations. The original is only read.
import subprocess, sys
S='/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag/'
src=open('/private/tmp/claude-501/s/487294313792/scratchpad/ship/bench-ship','rb').read()
assert src[:4]==bytes.fromhex('cffaedfe')   # thin 64-bit Mach-O: file offset = address - 0x100000000
M=(0x37ea30, 0x52801fe8, 0x52800000|(2<<5)|8)      # Makoto closure: selector 0xff -> 2 (Counts in the milestone 52 tree, all Rust)
R=(0x37efd0, 0xaa0103f9, 0x52801ff9)               # Rust closure: selector argument -> 0xff (none, all Makoto)
for name, edits in dict(same=[], makoto=[R], rust=[M], swap=[M,R]).items():
    b=bytearray(src)
    for off, old, new in edits:
        assert int.from_bytes(b[off:off+4],'little')==old, hex(off)
        b[off:off+4]=new.to_bytes(4,'little')
    p=S+'bin-range-'+name; open(p,'wb').write(b)
    subprocess.run(['chmod','+x',p],check=True)
    subprocess.run(['codesign','-f','-s','-',p],check=True,capture_output=True)
    print(name, len(edits), 'edits', p)
