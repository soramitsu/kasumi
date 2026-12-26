-- Generated from rank::query_compare with and without makoto-rank.
import Std
namespace Kasumi.TextRank.Source

def before (left right : BitVec 32) : Bool :=
  let v0 := right.sshiftRight 31
  let v1 := v0 >>> 1
  let v2 := v1 ^^^ right
  let v3 := left.sshiftRight 31
  let v4 := v3 >>> 1
  let v5 := v4 ^^^ left
  let v6 := v2.slt v5
  v6

def makotoBefore (left right : BitVec 32) : Bool :=
  let v0 := left.sshiftRight 31
  let v1 := v0 >>> 1
  let v2 := v1 ^^^ left
  let v3 := right.sshiftRight 31
  let v4 := v3 >>> 1
  let v5 := v4 ^^^ right
  let v6 := v5.slt v2
  v6

end Kasumi.TextRank.Source
