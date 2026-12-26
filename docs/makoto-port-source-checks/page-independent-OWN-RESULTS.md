# Page decoder, independent results (written before reading any claimed number)
Read beforehand: package README (states 1,002 obligations, 21 examples, 18+1 controls), page_decode.py, the previous version of pages.md, the edits of pages-variants.py (not its results).

## Regeneration (v3 f3491b6f/688007d1, load 145-157): exit 0
page.c reproduced byte for byte, sha256 954d0b35...bbf43. 1,002 obligations searched, replayed and accepted under makoto-linear/4, 0 rejected candidates; 13 functions in Core, 26 spec functions, 33 lemmas, 21 examples (21 of 21 in the interpreter, 21 native agree, 0 not run); 19 negative controls (18 source, 1 example); release, verify, locked rebuild with the same generation. Log logs/regen.log.

## Contracts
page.spec.mkt is identical (28 declarations, 21 examples). page.mkt 16 -> 12 functions: removed last, same, small, wide; no retained contract changed; only the body of order changed. page.proof.mkt 46 -> 33 lemmas; the 13 removed served the removed functions; no retained lemma changed. No exported contract is weaker. Nothing removed carried a guarantee Rust relies on.

## Behaviour
Page::decode, feature off against feature on (two executables, established profile): 3,823,929 inputs, all digests equal, every status 200-215 reached, 786,021 accepted. The generated C alone against the Rust result: 3,823,672 inputs equal under ASan+UBSan and at -O3, exact-size buffers, odd page address. Seven C mutants: each caught. The previous page.c is equal too on a smaller stream (seed 2).

## Lean
No sorry/admit/axiom/native_decide in the two modules. page_decode.py --check exit 0. Complete check.py from the frozen copy: exit 0, 120 source checks, 305 build jobs, 14,016 theorems audited, kernel replay passed (390 s, load 160).

## Source check: 130 mutations, 96 rejected, 34 accepted (logs/mutants-final.log). End to end: a shadowed `makoto` in PageDecode.lean makes decoders_agree `rfl` and passes page_decode.py, lake build, Audit.lean and leanchecker. A decorator on regenerate() makes regenerate.py print Verified without tools, and the check accepts it.

## Tests so far
Feature on, release, --features test-utils: lib 1015 passed, 0 failed, 13 ignored; deployed_format 4 passed; openbao 1 ignored; doc 2 passed.

## Shipping profile, seven processes, load 147-189 (logs/table-ship.txt)
tree_memory/point n=7 makoto= 13027.1 rust= 13604.5 ratio=0.997 (0.975-1.010) wall=0.997 | P-only 0.998 (0.996-0.999) procs=7 makoto=12890.3 rust=12860.4 pairs P/E/mixed=109/13/88
tree_memory/scan100 n=7 makoto= 28960.9 rust= 28981.1 ratio=0.999 (0.996-1.002) wall=0.999 | P-only 0.999 (0.995-1.000) procs=7 makoto=28705.7 rust=28647.5 pairs P/E/mixed=132/7/71
tree_memory/scan5000 n=7 makoto= 864703.1 rust= 821118.5 ratio=0.998 (0.960-1.075) wall=0.973 | P-only 0.999 (0.993-1.003) procs=7 makoto=773752.6 rust=767710.9 pairs P/E/mixed=115/1/94
control_rust/leaf8 n=7 makoto= 57.5 rust= 57.1 ratio=0.999 (0.997-1.015) wall=1.000 | P-only 1.000 (0.998-1.004) procs=7 makoto=56.9 rust=56.9 pairs P/E/mixed=155/4/51
control_makoto/leaf8 n=7 makoto= 61.7 rust= 61.8 ratio=0.999 (0.999-1.007) wall=0.999 | P-only 0.999 (0.989-1.005) procs=7 makoto=61.4 rust=61.3 pairs P/E/mixed=137/5/68
control_rust/leaf128_p0 n=7 makoto= 619.3 rust= 619.1 ratio=1.001 (0.991-1.005) wall=1.000 | P-only 1.001 (0.993-1.008) procs=6 makoto=606.3 rust=606.4 pairs P/E/mixed=122/36/52
control_makoto/leaf128_p0 n=7 makoto= 557.3 rust= 564.3 ratio=1.001 (0.988-1.021) wall=1.009 | P-only 1.005 (0.994-1.015) procs=6 makoto=542.4 rust=543.1 pairs P/E/mixed=99/41/70
control_rust/leaf128_p12 n=7 makoto= 579.9 rust= 574.6 ratio=1.003 (0.989-1.029) wall=1.002 | P-only 1.000 (0.990-1.008) procs=7 makoto=562.1 rust=562.1 pairs P/E/mixed=118/24/68
control_makoto/leaf128_p12 n=7 makoto= 593.6 rust= 590.4 ratio=0.997 (0.952-1.005) wall=1.002 | P-only 1.000 (0.994-1.006) procs=7 makoto=586.5 rust=586.6 pairs P/E/mixed=156/4/50
control_rust/leaf64_p200 n=7 makoto= 514.8 rust= 514.2 ratio=1.000 (0.991-1.002) wall=1.001 | P-only 0.998 (0.990-1.008) procs=7 makoto=509.8 rust=510.0 pairs P/E/mixed=161/4/45
control_makoto/leaf64_p200 n=7 makoto= 550.1 rust= 549.2 ratio=0.998 (0.996-1.001) wall=0.998 | P-only 0.998 (0.995-1.004) procs=7 makoto=544.2 rust=544.5 pairs P/E/mixed=143/12/55
control_rust/branch128_p28 n=7 makoto= 597.9 rust= 598.9 ratio=0.999 (0.997-1.001) wall=1.000 | P-only 0.999 (0.994-1.005) procs=7 makoto=594.2 rust=592.2 pairs P/E/mixed=134/16/60
control_makoto/branch128_p28 n=7 makoto= 583.0 rust= 582.0 ratio=0.999 (0.993-1.003) wall=0.999 | P-only 0.999 (0.995-1.003) procs=7 makoto=578.3 rust=578.1 pairs P/E/mixed=168/3/39
page_decode/leaf1 n=7 makoto= 144.9 rust= 147.4 ratio=1.016 (0.996-1.019) wall=1.016 | P-only 1.016 (1.012-1.019) procs=7 makoto=143.7 rust=145.9 pairs P/E/mixed=137/3/70
page_decode/leaf8 n=7 makoto= 597.9 rust= 596.6 ratio=0.995 (0.988-1.016) wall=0.995 | P-only 0.995 (0.988-1.010) procs=7 makoto=596.3 rust=591.8 pairs P/E/mixed=130/12/68
page_decode/leaf32 n=7 makoto= 2136.3 rust= 2166.8 ratio=0.998 (0.983-1.000) wall=0.996 | P-only 0.994 (0.990-1.000) procs=7 makoto=2118.2 rust=2113.4 pairs P/E/mixed=104/18/88
page_decode/leaf128_p0 n=7 makoto= 3924.8 rust= 3951.8 ratio=0.995 (0.994-1.015) wall=0.998 | P-only 0.997 (0.995-1.017) procs=7 makoto=3911.8 rust=3918.0 pairs P/E/mixed=137/24/49
page_decode/leaf128_p12 n=7 makoto= 4699.2 rust= 4708.5 ratio=0.997 (0.993-1.002) wall=1.001 | P-only 0.999 (0.996-1.002) procs=7 makoto=4660.8 rust=4654.2 pairs P/E/mixed=134/6/70
page_decode/leaf128_p28 n=7 makoto= 5676.0 rust= 5673.2 ratio=1.000 (0.996-1.005) wall=1.001 | P-only 1.001 (0.997-1.003) procs=7 makoto=5635.4 rust=5632.9 pairs P/E/mixed=111/22/77
page_decode/leaf128_p60 n=7 makoto= 7973.6 rust= 7710.6 ratio=0.999 (0.982-1.003) wall=1.001 | P-only 1.001 (0.997-1.003) procs=7 makoto=7634.1 rust=7637.0 pairs P/E/mixed=114/14/82
page_decode/leaf64_p200 n=7 makoto= 8220.8 rust= 8196.7 ratio=0.997 (0.994-0.999) wall=0.997 | P-only 0.997 (0.994-0.999) procs=7 makoto=8200.8 rust=8176.8 pairs P/E/mixed=134/5/71
page_decode/leaf24_p1016 n=7 makoto= 12773.1 rust= 12760.6 ratio=1.000 (0.995-1.003) wall=1.000 | P-only 1.000 (0.994-1.001) procs=7 makoto=12748.0 rust=12733.5 pairs P/E/mixed=155/6/49
page_decode/leaf15_v2048 n=7 makoto= 14766.7 rust= 14727.9 ratio=0.999 (0.993-1.003) wall=1.001 | P-only 1.002 (0.994-1.003) procs=7 makoto=14657.3 rust=14666.7 pairs P/E/mixed=123/11/76
page_decode/leaf_overflow n=7 makoto= 5407.4 rust= 5631.4 ratio=1.016 (1.013-1.018) wall=1.018 | P-only 1.017 (1.013-1.018) procs=7 makoto=5320.3 rust=5405.7 pairs P/E/mixed=112/24/74
page_decode/leaf_mixed n=7 makoto= 5118.7 rust= 5124.3 ratio=1.000 (0.996-1.003) wall=1.000 | P-only 1.000 (0.997-1.004) procs=7 makoto=5086.6 rust=5084.6 pairs P/E/mixed=143/14/53
page_decode/branch2 n=7 makoto= 180.0 rust= 181.6 ratio=1.002 (0.999-1.006) wall=1.003 | P-only 1.001 (0.999-1.007) procs=7 makoto=178.7 rust=178.8 pairs P/E/mixed=133/11/66
page_decode/branch128_p12 n=7 makoto= 5983.1 rust= 5909.8 ratio=1.005 (1.000-1.011) wall=1.005 | P-only 1.006 (1.004-1.011) procs=7 makoto=5742.9 rust=5776.0 pairs P/E/mixed=110/26/74
page_decode/branch128_p28 n=7 makoto= 6811.5 rust= 6828.3 ratio=1.005 (1.000-1.015) wall=1.006 | P-only 1.007 (1.004-1.015) procs=7 makoto=6739.5 rust=6775.6 pairs P/E/mixed=112/9/89
page_decode/branch128_p120 n=7 makoto= 12590.8 rust= 12634.9 ratio=1.005 (0.995-1.010) wall=1.004 | P-only 1.005 (1.001-1.014) procs=7 makoto=12456.9 rust=12502.9 pairs P/E/mixed=112/20/78
page_parse/leaf1 n=7 makoto= 34.4 rust= 29.8 ratio=0.887 (0.874-0.890) wall=0.881 | P-only 0.887 (0.873-0.891) procs=7 makoto=33.6 rust=29.7 pairs P/E/mixed=147/1/62
page_parse/leaf8 n=7 makoto= 61.1 rust= 56.8 ratio=0.936 (0.927-0.943) wall=0.936 | P-only 0.936 (0.932-0.943) procs=7 makoto=60.6 rust=56.5 pairs P/E/mixed=134/6/70
page_parse/leaf32 n=7 makoto= 209.8 rust= 201.7 ratio=0.964 (0.948-0.988) wall=0.962 | P-only 0.963 (0.952-0.988) procs=7 makoto=208.0 rust=199.0 pairs P/E/mixed=131/7/72
page_parse/leaf128_p0 n=7 makoto= 546.2 rust= 612.8 ratio=1.123 (1.106-1.142) wall=1.116 | P-only 1.130 (1.109-1.164) procs=7 makoto=537.1 rust=610.1 pairs P/E/mixed=126/8/76
page_parse/leaf128_p12 n=7 makoto= 586.1 rust= 559.8 ratio=0.956 (0.942-0.965) wall=0.955 | P-only 0.954 (0.948-0.961) procs=7 makoto=585.2 rust=558.2 pairs P/E/mixed=131/5/74
page_parse/leaf128_p28 n=7 makoto= 641.2 rust= 628.0 ratio=0.966 (0.937-0.987) wall=0.959 | P-only 0.962 (0.947-0.984) procs=7 makoto=630.1 rust=602.7 pairs P/E/mixed=131/9/70
page_parse/leaf128_p60 n=7 makoto= 704.7 rust= 672.0 ratio=0.952 (0.937-0.970) wall=0.953 | P-only 0.953 (0.945-0.972) procs=7 makoto=701.9 rust=669.8 pairs P/E/mixed=137/1/72
page_parse/leaf64_p200 n=7 makoto= 550.1 rust= 515.5 ratio=0.940 (0.936-0.946) wall=0.941 | P-only 0.939 (0.937-0.943) procs=7 makoto=546.3 rust=513.9 pairs P/E/mixed=155/1/54
page_parse/leaf24_p1016 n=7 makoto= 738.5 rust= 684.2 ratio=0.947 (0.943-0.951) wall=0.948 | P-only 0.947 (0.943-0.948) procs=7 makoto=722.2 rust=683.7 pairs P/E/mixed=145/9/56
page_parse/leaf15_v2048 n=7 makoto= 184.3 rust= 178.0 ratio=0.969 (0.959-0.970) wall=0.968 | P-only 0.967 (0.961-0.970) procs=7 makoto=179.9 rust=174.0 pairs P/E/mixed=127/50/33
page_parse/leaf_overflow n=7 makoto= 501.1 rust= 571.5 ratio=1.127 (1.113-1.130) wall=1.128 | P-only 1.127 (1.111-1.130) procs=7 makoto=501.1 rust=563.9 pairs P/E/mixed=135/5/70
page_parse/leaf_mixed n=7 makoto= 500.3 rust= 498.0 ratio=0.983 (0.967-0.991) wall=0.983 | P-only 0.984 (0.970-0.990) procs=7 makoto=499.3 rust=490.6 pairs P/E/mixed=142/23/45
page_parse/branch2 n=7 makoto= 35.5 rust= 33.5 ratio=0.954 (0.930-0.976) wall=0.956 | P-only 0.947 (0.929-0.981) procs=7 makoto=35.3 rust=33.3 pairs P/E/mixed=132/4/74
page_parse/branch128_p12 n=7 makoto= 548.8 rust= 560.9 ratio=1.023 (1.017-1.032) wall=1.020 | P-only 1.021 (1.011-1.032) procs=7 makoto=545.4 rust=557.2 pairs P/E/mixed=145/7/58
page_parse/branch128_p28 n=7 makoto= 578.8 rust= 595.2 ratio=1.023 (1.020-1.037) wall=1.024 | P-only 1.023 (1.020-1.029) procs=7 makoto=577.9 rust=590.8 pairs P/E/mixed=147/7/56
page_parse/branch128_p120 n=7 makoto= 804.0 rust= 821.4 ratio=1.011 (1.009-1.023) wall=1.011 | P-only 1.011 (1.008-1.017) procs=7 makoto=802.3 rust=811.4 pairs P/E/mixed=159/2/49
page_parse/all_shapes n=7 makoto= 549.0 rust= 541.9 ratio=0.977 (0.971-0.998) wall=0.986 | P-only 0.983 (0.971-1.006) procs=7 makoto=541.8 rust=533.6 pairs P/E/mixed=173/1/36
page_decode/all_shapes n=7 makoto= 6258.5 rust= 6308.9 ratio=1.004 (0.995-1.022) wall=1.004 | P-only 1.002 (0.990-1.006) procs=7 makoto=6124.4 rust=6123.1 pairs P/E/mixed=108/3/99
page_parse/refused_tag_first n=7 makoto= 69.5 rust= 66.7 ratio=0.969 (0.963-0.977) wall=0.968 | P-only 0.968 (0.960-0.976) procs=7 makoto=68.4 rust=66.2 pairs P/E/mixed=147/4/59
page_decode/refused_tag_first n=7 makoto= 3985.3 rust= 3974.3 ratio=0.994 (0.991-1.001) wall=0.993 | P-only 0.993 (0.992-0.996) procs=7 makoto=3959.3 rust=3934.7 pairs P/E/mixed=113/16/81
page_parse/refused_key_first n=7 makoto= 69.0 rust= 66.9 ratio=0.967 (0.959-0.975) wall=0.970 | P-only 0.967 (0.962-0.974) procs=7 makoto=68.7 rust=66.8 pairs P/E/mixed=142/5/63
page_decode/refused_key_first n=7 makoto= 3997.6 rust= 4319.3 ratio=0.995 (0.993-1.023) wall=0.994 | P-only 0.995 (0.990-1.012) procs=7 makoto=3957.1 rust=3932.9 pairs P/E/mixed=97/22/91
page_parse/refused_tag_middle n=7 makoto= 383.3 rust= 365.3 ratio=0.964 (0.944-1.018) wall=0.964 | P-only 0.964 (0.951-0.984) procs=7 makoto=377.2 rust=363.2 pairs P/E/mixed=122/4/84
page_decode/refused_tag_middle n=7 makoto= 4232.5 rust= 4228.3 ratio=0.995 (0.993-1.004) wall=0.994 | P-only 0.994 (0.987-0.997) procs=7 makoto=4219.9 rust=4196.2 pairs P/E/mixed=106/12/92
page_parse/refused_key_middle n=7 makoto= 388.1 rust= 362.0 ratio=0.940 (0.926-0.969) wall=0.940 | P-only 0.940 (0.926-0.950) procs=7 makoto=386.3 rust=362.3 pairs P/E/mixed=137/4/69
page_decode/refused_key_middle n=7 makoto= 4235.1 rust= 4207.5 ratio=0.993 (0.991-0.997) wall=0.994 | P-only 0.993 (0.991-0.996) procs=6 makoto=4222.4 rust=4192.1 pairs P/E/mixed=109/44/57
page_parse/refused_tag_last n=7 makoto= 627.1 rust= 606.4 ratio=0.969 (0.942-0.976) wall=0.969 | P-only 0.964 (0.960-0.973) procs=7 makoto=621.3 rust=601.9 pairs P/E/mixed=145/10/55
page_decode/refused_tag_last n=7 makoto= 4493.2 rust= 4448.9 ratio=0.992 (0.988-0.994) wall=0.992 | P-only 0.991 (0.989-0.994) procs=7 makoto=4467.1 rust=4427.7 pairs P/E/mixed=129/23/58
page_parse/refused_key_last n=7 makoto= 645.3 rust= 615.4 ratio=0.943 (0.932-0.957) wall=0.946 | P-only 0.946 (0.931-0.960) procs=7 makoto=642.3 rust=608.6 pairs P/E/mixed=143/7/60
page_decode/refused_key_last n=7 makoto= 4469.9 rust= 4434.0 ratio=0.992 (0.991-0.993) wall=0.991 | P-only 0.991 (0.990-0.993) procs=7 makoto=4465.0 rust=4423.6 pairs P/E/mixed=147/7/56
tree_store/point n=7 makoto= 469627.0 rust= 474953.0 ratio=1.012 (0.962-1.038) wall=1.043 | P-only 0.995 (0.957-1.036) procs=7 makoto=468727.4 rust=468581.7 pairs P/E/mixed=100/3/107
tree_store/scan100 n=7 makoto= 560037.8 rust= 551681.0 ratio=1.004 (0.991-1.011) wall=0.998 | P-only 1.000 (0.993-1.008) procs=7 makoto=530501.3 rust=531785.2 pairs P/E/mixed=116/2/92
tree_store/scan5000 n=7 makoto=7930255.2 rust=7943286.5 ratio=1.000 (0.980-1.054) wall=1.029 | P-only 1.006 (0.992-1.041) procs=7 makoto=7781539.1 rust=7888309.9 pairs P/E/mixed=125/2/83

## Cause (before reading another explanation)
Small pages: a fixed 4 ns a page. Two out-of-line C calls from an out-of-line binding, slice descriptors written to the stack and loaded back, 12 callee-saved registers saved again in entries, four byte compares for the mark. Rust is one function.
Long shared prefixes: the loop differs from Rust in the key order only. The C keeps the range guard that the contract of order already proves, tests n for zero, and forms the result from two flags; the page pointer is spilled across memcmp. In a separate harness (logs/variants.txt, 7 runs) the generated C measured 0.931-0.985 on leaves with a prefix; the same C with a three-way result and no guard measured 0.982-1.049.

## Tests, feature off: lib 1007 passed, 0 failed, 8 ignored; deployed_format 4; openbao 1 ignored; doc 2. The difference of 8 is makoto_tests.

## Established profile, seven processes, load 168-231 (logs/table-est.txt)
tree_memory/point n=7 makoto= 13137.8 rust= 15584.4 ratio=1.126 (1.117-1.156) wall=1.124 | P-only 1.121 (1.119-1.137) procs=7 makoto=13053.9 rust=14661.6 pairs P/E/mixed=130/2/78
tree_memory/scan100 n=7 makoto= 29609.1 rust= 31876.0 ratio=1.079 (1.076-1.133) wall=1.079 | P-only 1.077 (1.075-1.096) procs=7 makoto=29563.2 rust=31801.6 pairs P/E/mixed=146/13/51
tree_memory/scan5000 n=7 makoto= 865208.4 rust= 920259.1 ratio=1.046 (1.002-1.067) wall=1.045 | P-only 1.044 (0.862-1.087) procs=7 makoto=796335.9 rust=816828.1 pairs P/E/mixed=97/3/110
control_rust/leaf8 n=7 makoto= 128.7 rust= 127.6 ratio=0.998 (0.992-1.000) wall=0.999 | P-only 0.999 (0.996-1.001) procs=7 makoto=127.7 rust=127.4 pairs P/E/mixed=147/3/60
control_makoto/leaf8 n=7 makoto= 65.7 rust= 65.4 ratio=1.001 (0.997-1.004) wall=1.000 | P-only 1.000 (0.997-1.002) procs=7 makoto=64.8 rust=64.9 pairs P/E/mixed=148/15/47
control_rust/leaf128_p0 n=7 makoto= 1378.7 rust= 1376.0 ratio=1.001 (0.997-1.003) wall=1.000 | P-only 1.001 (0.996-1.003) procs=7 makoto=1372.4 rust=1372.3 pairs P/E/mixed=159/6/45
control_makoto/leaf128_p0 n=7 makoto= 572.3 rust= 583.4 ratio=0.995 (0.985-1.012) wall=0.999 | P-only 0.997 (0.985-1.008) procs=7 makoto=564.8 rust=567.1 pairs P/E/mixed=137/33/40
control_rust/leaf128_p12 n=7 makoto= 1431.1 rust= 1482.4 ratio=1.003 (1.000-1.040) wall=1.001 | P-only 1.001 (0.998-1.005) procs=7 makoto=1412.8 rust=1414.1 pairs P/E/mixed=111/25/74
control_makoto/leaf128_p12 n=7 makoto= 597.2 rust= 597.6 ratio=1.002 (0.990-1.004) wall=1.004 | P-only 1.003 (0.993-1.006) procs=7 makoto=591.8 rust=592.0 pairs P/E/mixed=177/10/23
control_rust/leaf64_p200 n=7 makoto= 967.0 rust= 963.8 ratio=0.999 (0.997-1.001) wall=0.999 | P-only 0.999 (0.996-1.004) procs=7 makoto=952.8 rust=954.5 pairs P/E/mixed=126/24/60
control_makoto/leaf64_p200 n=7 makoto= 554.2 rust= 559.5 ratio=1.001 (0.999-1.005) wall=1.002 | P-only 1.001 (0.999-1.008) procs=7 makoto=548.4 rust=550.5 pairs P/E/mixed=151/4/55
control_rust/branch128_p28 n=7 makoto= 1386.7 rust= 1381.4 ratio=1.000 (0.991-1.022) wall=1.000 | P-only 0.999 (0.996-1.019) procs=7 makoto=1380.2 rust=1380.0 pairs P/E/mixed=148/1/61
control_makoto/branch128_p28 n=7 makoto= 588.8 rust= 591.1 ratio=1.001 (0.993-1.016) wall=1.001 | P-only 1.000 (0.993-1.012) procs=7 makoto=586.3 rust=585.9 pairs P/E/mixed=156/11/43
page_decode/leaf1 n=7 makoto= 191.7 rust= 200.7 ratio=1.047 (1.038-1.052) wall=1.046 | P-only 1.048 (1.042-1.052) procs=7 makoto=189.7 rust=198.6 pairs P/E/mixed=125/1/84
page_decode/leaf8 n=7 makoto= 647.3 rust= 706.1 ratio=1.088 (1.085-1.094) wall=1.088 | P-only 1.088 (1.087-1.094) procs=7 makoto=641.9 rust=698.3 pairs P/E/mixed=138/8/64
page_decode/leaf32 n=7 makoto= 2183.0 rust= 2383.6 ratio=1.088 (1.082-1.091) wall=1.087 | P-only 1.088 (1.086-1.090) procs=7 makoto=2174.2 rust=2365.2 pairs P/E/mixed=141/13/56
page_decode/leaf128_p0 n=7 makoto= 3971.4 rust= 4822.6 ratio=1.213 (1.209-1.217) wall=1.211 | P-only 1.211 (1.207-1.217) procs=7 makoto=3955.1 rust=4780.6 pairs P/E/mixed=135/24/51
page_decode/leaf128_p12 n=7 makoto= 4699.6 rust= 5582.9 ratio=1.186 (1.181-1.202) wall=1.184 | P-only 1.182 (1.178-1.185) procs=7 makoto=4689.9 rust=5547.9 pairs P/E/mixed=140/8/62
page_decode/leaf128_p28 n=7 makoto= 5663.6 rust= 6546.2 ratio=1.154 (1.152-1.158) wall=1.152 | P-only 1.152 (1.147-1.156) procs=7 makoto=5656.5 rust=6521.0 pairs P/E/mixed=130/18/62
page_decode/leaf128_p60 n=7 makoto= 7699.3 rust= 8611.3 ratio=1.115 (1.112-1.122) wall=1.115 | P-only 1.115 (1.113-1.119) procs=7 makoto=7637.7 rust=8519.7 pairs P/E/mixed=120/23/67
page_decode/leaf64_p200 n=7 makoto= 8297.9 rust= 8695.4 ratio=1.050 (1.046-1.057) wall=1.050 | P-only 1.048 (1.046-1.050) procs=7 makoto=8279.2 rust=8675.4 pairs P/E/mixed=158/11/41
page_decode/leaf24_p1016 n=7 makoto= 12877.7 rust= 12975.9 ratio=1.010 (1.009-1.011) wall=1.010 | P-only 1.010 (1.008-1.018) procs=7 makoto=12783.8 rust=12919.6 pairs P/E/mixed=137/11/62
page_decode/leaf15_v2048 n=7 makoto= 14830.1 rust= 14970.9 ratio=1.007 (0.998-1.009) wall=1.005 | P-only 1.007 (1.001-1.009) procs=7 makoto=14667.5 rust=14770.8 pairs P/E/mixed=122/21/67
page_decode/leaf_overflow n=7 makoto= 5343.6 rust= 6503.9 ratio=1.214 (1.211-1.216) wall=1.215 | P-only 1.214 (1.213-1.216) procs=7 makoto=5331.5 rust=6476.8 pairs P/E/mixed=144/5/61
page_decode/leaf_mixed n=7 makoto= 5165.4 rust= 5827.1 ratio=1.130 (1.128-1.145) wall=1.128 | P-only 1.128 (1.122-1.129) procs=7 makoto=5123.8 rust=5769.8 pairs P/E/mixed=123/19/68
page_decode/branch2 n=7 makoto= 224.8 rust= 240.2 ratio=1.067 (1.065-1.110) wall=1.067 | P-only 1.068 (1.066-1.110) procs=7 makoto=224.4 rust=239.4 pairs P/E/mixed=138/12/60
page_decode/branch128_p12 n=7 makoto= 5763.3 rust= 6586.6 ratio=1.142 (1.136-1.150) wall=1.141 | P-only 1.140 (1.136-1.142) procs=7 makoto=5757.0 rust=6564.9 pairs P/E/mixed=146/11/53
page_decode/branch128_p28 n=7 makoto= 6814.6 rust= 7634.9 ratio=1.121 (1.105-1.150) wall=1.121 | P-only 1.121 (1.116-1.125) procs=7 makoto=6769.5 rust=7577.1 pairs P/E/mixed=126/11/73
page_decode/branch128_p120 n=7 makoto= 12819.5 rust= 13425.1 ratio=1.061 (1.045-1.075) wall=1.063 | P-only 1.064 (1.055-1.068) procs=7 makoto=12586.1 rust=13349.2 pairs P/E/mixed=128/16/66
page_parse/leaf1 n=7 makoto= 33.2 rust= 44.2 ratio=1.324 (1.309-1.354) wall=1.343 | P-only 1.327 (1.312-1.364) procs=7 makoto=33.0 rust=44.1 pairs P/E/mixed=146/4/60
page_parse/leaf8 n=7 makoto= 65.0 rust= 128.2 ratio=1.975 (1.953-2.005) wall=1.980 | P-only 1.975 (1.953-2.005) procs=7 makoto=64.7 rust=127.5 pairs P/E/mixed=153/6/51
page_parse/leaf32 n=7 makoto= 212.1 rust= 392.2 ratio=1.865 (1.837-1.913) wall=1.856 | P-only 1.850 (1.833-1.906) procs=7 makoto=210.2 rust=388.6 pairs P/E/mixed=135/6/69
page_parse/leaf128_p0 n=7 makoto= 556.1 rust= 1389.0 ratio=2.510 (2.446-2.569) wall=2.537 | P-only 2.500 (2.426-2.558) procs=7 makoto=553.9 rust=1377.2 pairs P/E/mixed=146/23/41
page_parse/leaf128_p12 n=7 makoto= 590.8 rust= 1422.3 ratio=2.422 (2.379-2.437) wall=2.424 | P-only 2.419 (2.341-2.437) procs=7 makoto=585.1 rust=1410.0 pairs P/E/mixed=130/19/61
page_parse/leaf128_p28 n=7 makoto= 645.9 rust= 1477.1 ratio=2.316 (2.210-2.337) wall=2.319 | P-only 2.324 (2.235-2.339) procs=7 makoto=624.3 rust=1449.3 pairs P/E/mixed=138/11/61
page_parse/leaf128_p60 n=7 makoto= 703.8 rust= 1549.2 ratio=2.212 (2.115-2.228) wall=2.212 | P-only 2.212 (2.200-2.251) procs=6 makoto=690.2 rust=1523.0 pairs P/E/mixed=124/31/55
page_parse/leaf64_p200 n=7 makoto= 562.7 rust= 957.0 ratio=1.710 (1.689-1.727) wall=1.709 | P-only 1.717 (1.692-1.746) procs=7 makoto=554.2 rust=948.5 pairs P/E/mixed=131/9/70
page_parse/leaf24_p1016 n=7 makoto= 730.3 rust= 848.7 ratio=1.159 (1.154-1.167) wall=1.159 | P-only 1.159 (1.155-1.164) procs=7 makoto=723.2 rust=838.6 pairs P/E/mixed=168/6/36
page_parse/leaf15_v2048 n=7 makoto= 192.0 rust= 277.3 ratio=1.465 (1.445-1.473) wall=1.465 | P-only 1.459 (1.445-1.472) procs=7 makoto=188.8 rust=276.9 pairs P/E/mixed=152/26/32
page_parse/leaf_overflow n=7 makoto= 499.3 rust= 1636.4 ratio=3.297 (3.217-3.304) wall=3.290 | P-only 3.300 (3.224-3.323) procs=7 makoto=497.6 rust=1630.1 pairs P/E/mixed=154/7/49
page_parse/leaf_mixed n=7 makoto= 496.8 rust= 1111.0 ratio=2.245 (2.214-2.267) wall=2.243 | P-only 2.243 (2.217-2.267) procs=7 makoto=493.4 rust=1103.3 pairs P/E/mixed=156/15/39
page_parse/branch2 n=7 makoto= 38.1 rust= 53.5 ratio=1.405 (1.358-1.462) wall=1.405 | P-only 1.406 (1.402-1.465) procs=6 makoto=37.9 rust=53.2 pairs P/E/mixed=139/37/34
page_parse/branch128_p12 n=7 makoto= 551.0 rust= 1331.5 ratio=2.431 (2.377-2.450) wall=2.429 | P-only 2.429 (2.397-2.454) procs=7 makoto=548.7 rust=1332.3 pairs P/E/mixed=155/6/49
page_parse/branch128_p28 n=7 makoto= 592.1 rust= 1389.6 ratio=2.356 (2.319-2.366) wall=2.364 | P-only 2.364 (2.323-2.379) procs=7 makoto=583.6 rust=1376.9 pairs P/E/mixed=149/7/54
page_parse/branch128_p120 n=7 makoto= 834.5 rust= 1611.4 ratio=1.951 (1.908-2.004) wall=1.985 | P-only 1.953 (1.912-2.004) procs=7 makoto=822.5 rust=1598.7 pairs P/E/mixed=149/2/59
page_parse/all_shapes n=7 makoto= 597.5 rust= 1084.5 ratio=1.826 (1.769-1.884) wall=1.858 | P-only 1.826 (1.817-1.896) procs=7 makoto=564.6 rust=1042.8 pairs P/E/mixed=142/13/55
page_decode/all_shapes n=7 makoto= 6808.8 rust= 7154.6 ratio=1.079 (1.029-1.145) wall=1.068 | P-only 1.084 (1.065-1.112) procs=7 makoto=6211.9 rust=6812.3 pairs P/E/mixed=78/3/129
page_parse/refused_tag_first n=7 makoto= 66.3 rust= 70.5 ratio=1.043 (1.030-1.078) wall=1.039 | P-only 1.039 (1.036-1.079) procs=7 makoto=66.4 rust=69.9 pairs P/E/mixed=138/1/71
page_decode/refused_tag_first n=7 makoto= 4106.4 rust= 4000.6 ratio=1.002 (0.999-1.005) wall=1.001 | P-only 1.001 (0.992-1.002) procs=7 makoto=3976.6 rust=3983.6 pairs P/E/mixed=111/18/81
page_parse/refused_key_first n=7 makoto= 66.5 rust= 67.5 ratio=1.011 (0.998-1.051) wall=1.010 | P-only 1.013 (1.010-1.052) procs=7 makoto=65.6 rust=66.9 pairs P/E/mixed=121/5/84
page_decode/refused_key_first n=7 makoto= 3994.3 rust= 3989.8 ratio=1.000 (0.976-1.001) wall=1.000 | P-only 1.000 (0.980-1.002) procs=7 makoto=3972.8 rust=3973.0 pairs P/E/mixed=122/27/61
page_parse/refused_tag_middle n=7 makoto= 369.9 rust= 820.1 ratio=2.102 (2.083-2.163) wall=2.103 | P-only 2.094 (2.082-2.163) procs=7 makoto=369.0 rust=771.4 pairs P/E/mixed=131/6/73
page_decode/refused_tag_middle n=7 makoto= 4241.8 rust= 4673.9 ratio=1.103 (1.101-1.107) wall=1.103 | P-only 1.103 (1.100-1.110) procs=7 makoto=4238.3 rust=4671.5 pairs P/E/mixed=149/10/51
page_parse/refused_key_middle n=7 makoto= 382.1 rust= 776.2 ratio=2.039 (2.001-2.048) wall=2.044 | P-only 2.039 (2.010-2.050) procs=7 makoto=378.1 rust=768.8 pairs P/E/mixed=149/6/55
page_decode/refused_key_middle n=7 makoto= 4260.1 rust= 4677.6 ratio=1.100 (1.097-1.103) wall=1.100 | P-only 1.100 (1.096-1.100) procs=7 makoto=4241.7 rust=4663.9 pairs P/E/mixed=136/12/62
page_parse/refused_tag_last n=7 makoto= 621.6 rust= 1460.2 ratio=2.344 (2.306-2.357) wall=2.354 | P-only 2.351 (2.302-2.360) procs=7 makoto=616.0 rust=1441.0 pairs P/E/mixed=131/10/69
page_decode/refused_tag_last n=7 makoto= 4497.5 rust= 5344.7 ratio=1.191 (1.188-1.194) wall=1.190 | P-only 1.191 (1.187-1.195) procs=7 makoto=4478.3 rust=5331.9 pairs P/E/mixed=125/16/69
page_parse/refused_key_last n=7 makoto= 629.6 rust= 1444.5 ratio=2.295 (2.220-2.319) wall=2.315 | P-only 2.304 (2.220-2.320) procs=7 makoto=624.1 rust=1434.7 pairs P/E/mixed=147/8/55
page_decode/refused_key_last n=7 makoto= 4518.8 rust= 5356.7 ratio=1.187 (1.182-1.196) wall=1.187 | P-only 1.187 (1.183-1.196) procs=7 makoto=4493.2 rust=5335.6 pairs P/E/mixed=147/8/55
tree_store/point n=7 makoto= 550476.1 rust= 553856.2 ratio=1.008 (0.994-1.042) wall=1.035 | P-only 1.012 (0.967-1.039) procs=7 makoto=542767.6 rust=547812.9 pairs P/E/mixed=100/0/110
tree_store/scan100 n=7 makoto= 700295.6 rust= 684436.2 ratio=1.003 (0.977-1.022) wall=1.007 | P-only 1.003 (0.943-1.058) procs=7 makoto=635578.1 rust=626166.7 pairs P/E/mixed=95/0/115
tree_store/scan5000 n=7 makoto=9820058.6 rust=9656126.3 ratio=0.990 (0.968-1.009) wall=1.001 | P-only 1.000 (0.952-1.010) procs=7 makoto=9731809.9 rust=9636989.6 pairs P/E/mixed=109/1/100

## Added after the claims were opened
TOTAL cells 503 mismatches 0
ship parse 0.924-1.127 gm 0.974 | decode 0.988-1.009 gm 0.997 | store 0.992-1.016 gm 1.003 | tree 0.992-1.016 gm 1.001 | gm rust 300.5 makoto 310.8 | parse below 1: 18
est parse 1.053-3.295 gm 1.902 | decode 1.001-1.214 gm 1.100 | store 1.003-1.013 gm 1.006 | tree 1.003-1.122 gm 1.043 | gm rust 591.6 makoto 312.7 | parse below 1: 0
first parse 0.581-1.040 gm 0.886 | decode 0.954-1.007 gm 0.989 | store 0.995-1.023 gm 1.007 | tree 0.995-1.023 gm 1.006 | gm rust 298.6 makoto 338.5 | parse below 1: 19
SHIP 62 52 common 52
  page_decode/leaf1                mine 1.016 (0.996-1.019) theirs 0.988 (0.941-1.001) 
  page_decode/leaf64_p200          mine 0.997 (0.994-0.999) theirs 0.990 (0.985-0.992) DISJOINT
  page_parse/leaf1                 mine 0.887 (0.874-0.890) theirs 0.924 (0.909-0.948) DISJOINT
  page_parse/leaf128_p0            mine 1.123 (1.106-1.142) theirs 1.091 (0.978-1.117) 
  page_parse/leaf128_p12           mine 0.956 (0.942-0.965) theirs 0.932 (0.891-0.954) 
  page_parse/  mine    0.887-1.127 gm 0.976 below1 18/23
  page_parse/  theirs  0.924-1.127 gm 0.974 below1 18/23
  page_decode/ mine    0.992-1.016 gm 1.000 below1 13/23
  page_decode/ theirs  0.988-1.009 gm 0.997 below1 15/23
  tree_        mine    0.997-1.012 gm 1.002 below1 3/6
  tree_        theirs  0.992-1.016 gm 1.001 below1 3/6
  loss ns page/entry mine leaf1:3.8/3.80 leaf8:3.9/0.49 leaf32:7.3/0.23 leaf128_p0:-71.5/-0.56 leaf128_p12:25.8/0.20 leaf128_p28:22.1/0.17 leaf128_p60:33.7/0.26 leaf64_p200:33.0/0.52 leaf24_p1016:38.1/1.59 leaf15_v2048:6.2/0.41 leaf_overflow:-63.1/-0.49 branch2:1.6/0.82 branch128_p12:-12.4/-0.10 branch128_p28:-13.3/-0.10 branch128_p120:-8.8/-0.07
  loss ns page/entry theirs leaf1:2.4/2.37 leaf8:3.5/0.44 leaf32:9.3/0.29 leaf128_p0:-49.5/-0.39 leaf128_p12:42.1/0.33 leaf128_p28:29.7/0.23 leaf128_p60:33.9/0.26 leaf64_p200:35.1/0.55 leaf24_p1016:39.7/1.66 leaf15_v2048:6.8/0.45 leaf_overflow:-63.2/-0.49 branch2:1.7/0.84 branch128_p12:-13.1/-0.10 branch128_p28:-8.5/-0.07 branch128_p120:-6.6/-0.05
EST 62 52 common 52
  page_parse/leaf8                 mine 1.975 (1.953-2.005) theirs 2.001 (1.953-2.016) 
  page_parse/leaf32                mine 1.865 (1.837-1.913) theirs 1.901 (1.834-2.394) 
  page_parse/leaf128_p0            mine 2.510 (2.446-2.569) theirs 2.544 (2.501-2.575) 
  page_parse/branch2               mine 1.405 (1.358-1.462) theirs 1.453 (1.404-1.460) 
  page_parse/all_shapes            mine 1.826 (1.769-1.884) theirs 1.867 (1.721-1.908) 
  page_parse/refused_tag_first     mine 1.043 (1.030-1.078) theirs 1.065 (1.048-1.087) 
  page_parse/refused_key_first     mine 1.011 (0.998-1.051) theirs 1.053 (1.015-1.056) 
  page_parse/  mine    1.011-3.297 gm 1.890 below1 0/23
  page_parse/  theirs  1.053-3.295 gm 1.902 below1 0/23
  page_decode/ mine    1.000-1.214 gm 1.100 below1 0/23
  page_decode/ theirs  1.001-1.214 gm 1.100 below1 0/23
  tree_        mine    0.990-1.126 gm 1.041 below1 1/6
  tree_        theirs  1.003-1.122 gm 1.043 below1 0/6
Variant threeway (no guard, signed three-way result): geometric mean 1.043 against 0.987; equal to Rust on 2,878,178 inputs under ASan/UBSan and at -O3.

## Final additions
Server deployed_format_tests, dev profile: 6 passed with the feature on (185.59 s) and 6 off (183.71 s). Clippy -D warnings --all-targets --features test-utils: exit 0 both ways. Mutations: 96 rejected, 34 accepted, 3 controls accepted.
