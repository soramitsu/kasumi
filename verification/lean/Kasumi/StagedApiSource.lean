-- Extracted by scripts/staged_api.py.
namespace Kasumi.StagedApi.Source
def maxTtl : Nat := 86400000
def maxChunkAssertions : Nat := 512
def maxCollections : Nat := 1024
def maxChunks : Nat := 512
inductive AppendGuard where | index | shape | digest | writes | reads
  deriving DecidableEq
def appendGuards : List AppendGuard := [.index, .shape, .digest, .writes, .reads]
end Kasumi.StagedApi.Source
