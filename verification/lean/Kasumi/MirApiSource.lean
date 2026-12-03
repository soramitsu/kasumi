-- Generated from rustc MIR by scripts/mir_api.py.
import Kasumi.MirApiMachine

namespace Kasumi.MirApi

def compiled : Program
  | .resultLimit => [
    ⟨[], .call 2 .isAggregate (.copied 1) 1⟩,
    ⟨[], .branch (.moved 2) 3 2⟩,
    ⟨[(0, .loadLimit 1)], .jump 5⟩,
    ⟨[], .call 3 .pageSize (.copied 1) 4⟩,
    ⟨[(0, .someWord (.moved 3))], .jump 5⟩,
    ⟨[], .ret⟩]
  | .pageSize => [
    ⟨[(2, .loadLimit 1), (0, .unwrapOr (.moved 2) 100)], .jump 1⟩,
    ⟨[], .ret⟩]
  | .isAggregate => [
    ⟨[(3, .borrowAggregate 1), (2, .isEmpty (.moved 3))], .jump 1⟩,
    ⟨[(0, .negate (.moved 2))], .ret⟩]

end Kasumi.MirApi
