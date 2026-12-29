"""Every result type of gen_ret in functions that own big integers, with comparisons that return a constant from a group."""
import gen_ret, re
def module(sig):
    s=gen_ret.module(sig)
    # own a big integer in each inner function, one before the loop and one declared after it
    def own(m):
        head,body=m.group(1),m.group(2); k=body.rfind('\n    ')
        return head+'\n    let g = (x.len() as BigUint) + 340282366920938463463374607431768211456BigUint;'+body[:k]+'\n    let late = g + 2BigUint; let same = late == g;'+body[k:]+'\n}\n'
    return re.sub(r'(fn (?:same|ord|word|wordo|grp)\d+\([^\n]*\{)(.*?)\n\}\n',own,s,flags=re.S)
