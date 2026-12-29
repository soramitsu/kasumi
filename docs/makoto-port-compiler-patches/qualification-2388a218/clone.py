import ctypes,sys,os
c=ctypes.CDLL(None,use_errno=True); r=c.clonefile(os.fsencode(sys.argv[1]),os.fsencode(sys.argv[2]),0)
sys.exit(f"clonefile: {os.strerror(ctypes.get_errno())}" if r else 0)
