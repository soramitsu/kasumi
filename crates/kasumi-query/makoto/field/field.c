/* Generated from Makoto Core. */
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <limits.h>
#include <string.h>
_Static_assert(CHAR_BIT == 8 && UCHAR_MAX == 255, "byte width");
_Static_assert(sizeof(uint8_t) == 1 && sizeof(uint16_t) == 2 &&
               sizeof(uint32_t) == 4 && sizeof(uint64_t) == 8, "word widths");
_Static_assert(INT64_MIN == -INT64_MAX - 1, "signed interpretation");
_Static_assert(sizeof(unsigned int) <= sizeof(uint64_t), "unsigned arithmetic promotions");
_Static_assert(sizeof(void *) == 8 && sizeof(uintptr_t) == 8 &&
               sizeof(size_t) == 8, "target pointer and length widths");

#if defined(__clang__)
/* After inlining, clang may attribute an unroll miss to any calling function.
   Keep optimization diagnostics visible, including in the -Werror native recipe. */
#pragma clang diagnostic warning "-Wpass-failed"
#define MK_UNROLL_LOOP _Pragma("clang loop unroll(full)")
#elif defined(__GNUC__) && __GNUC__ >= 8
#define MK_UNROLL_LOOP _Pragma("GCC unroll 64")
#else
#define MK_UNROLL_LOOP
#endif
#if defined(__clang__) || defined(__GNUC__)
#define MK_UNUSED_LOCAL __attribute__((unused))
#else
#define MK_UNUSED_LOCAL
#endif

static void mk_bulk_backcopy32_chunk(void *out, const void *in, size_t first, size_t count, const uint64_t *args) {
    (void)args; __builtin_memcpy((uint32_t *)out + first, (const uint32_t *)in + first, count * sizeof(uint32_t));
}
static inline int mk_bulk_backcopy32(uint32_t *out, const uint32_t *in, size_t count, const uint64_t *args) {
    if (count > SIZE_MAX / sizeof(uint32_t)) return 0;
    uintptr_t d = (uintptr_t)out;
    uintptr_t s = (uintptr_t)in;
    if (d == s) return 1;
    if ((d > s ? d - s : s - d) < count * sizeof(uint32_t)) {
        if (d < s) return 0;
        __builtin_memmove(out, in, count * sizeof(uint32_t));
        return 1;
    }
    mk_bulk_backcopy32_chunk(out, in, 0, count, args);
    return 1;
}
static void mk_bulk_copy32_chunk(void *out, const void *in, size_t first, size_t count, const uint64_t *args) {
    (void)args; __builtin_memcpy((uint32_t *)out + first, (const uint32_t *)in + first, count * sizeof(uint32_t));
}
static inline int mk_bulk_copy32(uint32_t *out, const uint32_t *in, size_t count, const uint64_t *args) {
    if (count > SIZE_MAX / sizeof(uint32_t)) return 0;
    uintptr_t d = (uintptr_t)out;
    uintptr_t s = (uintptr_t)in;
    if (d == s) return 1;
    if ((d > s ? d - s : s - d) < count * sizeof(uint32_t)) {
        if (d > s) return 0;
        __builtin_memmove(out, in, count * sizeof(uint32_t));
        return 1;
    }
    mk_bulk_copy32_chunk(out, in, 0, count, args);
    return 1;
}

typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");
typedef struct { uint32_t data[3]; } mk_a3_uint32_t;
_Static_assert(offsetof(mk_a3_uint32_t, data) == 0 && sizeof(mk_a3_uint32_t) == 3 * sizeof(uint32_t), "mk_a3_uint32_t layout");
typedef struct { uint32_t data[64]; } mk_a64_uint32_t;
_Static_assert(offsetof(mk_a64_uint32_t, data) == 0 && sizeof(mk_a64_uint32_t) == 64 * sizeof(uint32_t), "mk_a64_uint32_t layout");
typedef struct { uint32_t data[16]; } mk_a16_uint32_t;
_Static_assert(offsetof(mk_a16_uint32_t, data) == 0 && sizeof(mk_a16_uint32_t) == 16 * sizeof(uint32_t), "mk_a16_uint32_t layout");
typedef struct { mk_a64_uint32_t f0; mk_a64_uint32_t f1; mk_a64_uint32_t f2; mk_a64_uint32_t f3; mk_a16_uint32_t f4; mk_a16_uint32_t f5; uint32_t f6; uint32_t f7; } mk_s0;
_Static_assert(offsetof(mk_s0, f0) == 0, "mk_s0 layout");
typedef struct { uint32_t data[2]; } mk_a2_uint32_t;
_Static_assert(offsetof(mk_a2_uint32_t, data) == 0 && sizeof(mk_a2_uint32_t) == 2 * sizeof(uint32_t), "mk_a2_uint32_t layout");
typedef struct { uint64_t data[2]; } mk_a2_uint64_t;
_Static_assert(offsetof(mk_a2_uint64_t, data) == 0 && sizeof(mk_a2_uint64_t) == 2 * sizeof(uint64_t), "mk_a2_uint64_t layout");
typedef struct { uint32_t *data; uint64_t len; } mk_slice_uint32_t;
_Static_assert(offsetof(mk_slice_uint32_t, data) == 0 && offsetof(mk_slice_uint32_t, len) == 8 && sizeof(mk_slice_uint32_t) == 16, "mk_slice_uint32_t layout");

static mk_unit mk_fn5(void);
static mk_a3_uint32_t mk_fn6(mk_s0 *v0, uint64_t v1, uint32_t v2, uint32_t v3);
static mk_a3_uint32_t mk_fn7(mk_s0 *v0, uint32_t v1, uint32_t v2);
static mk_a2_uint32_t mk_fn8(mk_s0 *v0, uint32_t v1, uint32_t v2);
static mk_a2_uint32_t mk_fn9(mk_s0 *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, mk_a16_uint32_t *v5);
static uint8_t mk_fn10(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t *v4, uint32_t *v5);
static uint32_t mk_fn11(uint64_t v0, uint64_t v1, uint32_t v2, uint32_t v3);
static uint8_t mk_fn12(uint32_t v0, uint32_t v1, uint32_t *v2);
static mk_unit mk_fn13(mk_slice_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3);
static mk_unit mk_fn14(mk_slice_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3);
static uint32_t mk_fn15(uint32_t v0, uint32_t v1);
static uint32_t mk_fn16(uint32_t v0, uint32_t v1);
static uint32_t mk_fn17(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3);
static inline __attribute__((always_inline)) mk_unit mk_fn18(mk_slice_uint32_t *v0, mk_slice_uint32_t *v1, mk_slice_uint32_t *v2, uint64_t v3);
static uint32_t mk_fn19(mk_slice_uint32_t *v0, uint64_t v1);
static uint64_t mk_fn20(mk_slice_uint32_t *v0, uint64_t v1, uint32_t v2);
static uint64_t mk_fn21(mk_slice_uint32_t *v0, uint64_t v1);
static mk_a2_uint32_t mk_fn22(mk_a64_uint32_t *v0, mk_a64_uint32_t *v1, uint64_t v2, uint32_t v3);
static uint32_t mk_fn23(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2, uint64_t v3);
static uint32_t mk_fn24(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2, uint64_t v3);
static uint32_t mk_fn25(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2, uint64_t v3);
static mk_unit mk_fn26(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2, uint64_t v3, uint32_t v4);
static mk_a2_uint32_t mk_fn27(mk_s0 *v0, uint64_t v1, uint32_t v2, uint32_t v3);
static inline __attribute__((always_inline)) uint64_t mk_fn28(mk_slice_uint32_t *v0, uint64_t v1, uint32_t v2);
static uint64_t mk_fn29(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2);
static uint64_t mk_fn30(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2);
static uint8_t mk_fn31(uint32_t v0, uint32_t v1, uint32_t v2);
static mk_unit mk_fn32(mk_a64_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3);
static mk_unit mk_fn33(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2);
static mk_unit mk_fn34(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2);
static mk_unit mk_fn35(mk_s0 *v0, uint64_t v1, uint32_t v2);
static mk_unit mk_fn36(mk_s0 *v0, uint32_t v1, uint32_t v2);
static inline __attribute__((always_inline)) uint64_t mk_fn37(mk_slice_uint32_t *v0, uint64_t v1, uint32_t v2);
static mk_a2_uint32_t mk_fn38(mk_slice_uint32_t *v0, mk_slice_uint32_t *v1, uint64_t v2, uint64_t v3);
static uint32_t mk_fn39(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, uint32_t v5);
static mk_a2_uint32_t mk_fn40(mk_s0 *v0, uint64_t v1, uint32_t v2, uint32_t v3);
static uint64_t mk_fn41(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2);
static mk_a2_uint32_t mk_fn42(mk_s0 *v0, uint32_t v1, uint32_t v2);
static mk_a2_uint32_t mk_fn43(mk_s0 *v0, uint32_t v1, uint32_t v2);
static uint64_t mk_fn44(mk_a16_uint32_t *v0, uint64_t v1, uint32_t v2);
static mk_unit mk_fn45(mk_a16_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3);
static mk_a2_uint64_t mk_fn46(mk_a16_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3, uint32_t v4, uint32_t v5);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}

static inline uint64_t mk_i_udivrem(uint64_t a, uint64_t b, int remainder) {
    if (b == 0) return 0;
    return remainder ? a % b : a / b;
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static mk_a3_uint32_t mk_fn6(mk_s0 *v0, uint64_t v1, uint32_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL mk_a2_uint32_t v11, v12;
    MK_UNUSED_LOCAL mk_a3_uint32_t v9, v18, v22;
    MK_UNUSED_LOCAL uint32_t v4, v13, v15, v17, v19, v20, v21;
    MK_UNUSED_LOCAL uint64_t v5;
    MK_UNUSED_LOCAL uint8_t v6, v7, v8, v10;
    v4 = (*v0).f6;
    v5 = mk_i_narrow((uint64_t)(v4), 64);
    v6 = ((uint64_t)(v5) > (uint64_t)(UINT64_C(64)));
    if (v6) {
        v7 = 1;
    }
    else {
        v8 = ((uint64_t)(v1) > (uint64_t)(v5));
        v7 = v8;
    }
    if (v7) {
        v9 = (mk_a3_uint32_t){ .data = { UINT64_C(0), UINT64_C(67), UINT64_C(0) } };
        return v9;
    }
    v10 = ((v5) == (UINT64_C(64)));
    if (v10) {
        v11 = mk_fn27(&((*v0)), v1, v2, v3);
        v12 = v11;
        v13 = mk_i_narrow((uint64_t)(v1), 32);
        v15 = v12.data[0];
        v17 = v12.data[1];
        v18 = (mk_a3_uint32_t){ .data = { v13, v15, v17 } };
        return v18;
    }
    (void)mk_fn32(&((*v0).f0), v5, v1, v2);
    (void)mk_fn32(&((*v0).f1), v5, v1, v2);
    (void)mk_fn32(&((*v0).f2), v5, v1, v3);
    (void)mk_fn32(&((*v0).f3), v5, v1, v3);
    v19 = (*v0).f6;
    v20 = mk_i_narrow((uint64_t)(v19) + (uint64_t)(UINT64_C(1)), 32);
    (*v0).f6 = v20;
    v21 = mk_i_narrow((uint64_t)(v1), 32);
    v22 = (mk_a3_uint32_t){ .data = { v21, UINT64_C(64), UINT64_C(0) } };
    return v22;
}
static mk_a3_uint32_t mk_fn7(mk_s0 *v0, uint32_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL mk_a3_uint32_t v8, v27, v29, v32;
    MK_UNUSED_LOCAL uint32_t v3, v6, v9, v16, v18, v22, v24, v26, v28;
    MK_UNUSED_LOCAL uint64_t v10, v12, v15, v21, v23, v31;
    MK_UNUSED_LOCAL uint8_t v4, v5, v7, v13, v14, v17, v19, v20, v30;
    v3 = (*v0).f6;
    v4 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(64)));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = (*v0).f7;
        v7 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(16)));
        v5 = v7;
    }
    if (v5) {
        v8 = (mk_a3_uint32_t){ .data = { UINT64_C(0), UINT64_C(67), UINT64_C(0) } };
        return v8;
    }
    v9 = (*v0).f6;
    v10 = mk_i_narrow((uint64_t)(v9), 64);
    v12 = mk_fn30(&((*v0).f1), v10, v1);
    v13 = ((uint64_t)(v12) < (uint64_t)(v10));
    if (v13) {
        v15 = (v12) % UINT64_C(64);
        v16 = (*v0).f0.data[v15];
        v17 = ((uint64_t)(v16) <= (uint64_t)(v1));
        v14 = v17;
    }
    else {
        v14 = 0;
    }
    if (v14) {
        v18 = (*v0).f7;
        v19 = ((uint64_t)(v18) < (uint64_t)(UINT64_C(16)));
        if (v19) {
            v21 = (v12) % UINT64_C(64);
            v22 = (*v0).f2.data[v21];
            v23 = (v12) % UINT64_C(64);
            v24 = (*v0).f3.data[v23];
            v20 = mk_fn31(v2, v22, v24);
        }
        else {
            v20 = 0;
        }
        if (v20) {
            (void)mk_fn36(&((*v0)), v1, v2);
            v26 = mk_i_narrow((uint64_t)(v12), 32);
            v27 = (mk_a3_uint32_t){ .data = { v26, UINT64_C(66), UINT64_C(0) } };
            return v27;
        }
        (void)mk_fn35(&((*v0)), v12, v2);
        v28 = mk_i_narrow((uint64_t)(v12), 32);
        v29 = (mk_a3_uint32_t){ .data = { v28, UINT64_C(65), UINT64_C(0) } };
        return v29;
    }
    v30 = ((uint64_t)(v12) > (uint64_t)(v10));
    if (v30) {
        v31 = v10;
    }
    else {
        v31 = v12;
    }
    v32 = mk_fn6(&((*v0)), v31, v1, v2);
    return v32;
}
static mk_a2_uint32_t mk_fn8(mk_s0 *v0, uint32_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL mk_a2_uint32_t v5, v7, v21, v22, v23, v24;
    MK_UNUSED_LOCAL uint32_t v3, v8, v11, v15, v18, v20;
    MK_UNUSED_LOCAL uint8_t v4, v6, v9, v12, v13, v16;
    v3 = (*v0).f6;
    v4 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(64)));
    if (v4) {
        v5 = (mk_a2_uint32_t){ .data = { UINT64_C(4294967295), UINT64_C(0) } };
        return v5;
    }
    v6 = ((uint64_t)(v1) > (uint64_t)(v2));
    if (v6) {
        v7 = (mk_a2_uint32_t){ .data = { UINT64_C(4294967295), UINT64_C(0) } };
        return v7;
    }
    v8 = (*v0).f6;
    v9 = ((v8) == (UINT64_C(1)));
    if (v9) {
        v11 = (*v0).f0.data[0];
        v12 = ((uint64_t)(v11) <= (uint64_t)(v2));
        if (v12) {
            v15 = (*v0).f1.data[0];
            v16 = ((uint64_t)(v1) <= (uint64_t)(v15));
            v13 = v16;
        }
        else {
            v13 = 0;
        }
        if (v13) {
            v18 = (*v0).f2.data[0];
            v20 = (*v0).f3.data[0];
            v21 = (mk_a2_uint32_t){ .data = { v18, v20 } };
            return v21;
        }
        v22 = (mk_a2_uint32_t){ .data = { UINT64_C(4294967295), UINT64_C(0) } };
        return v22;
    }
    v23 = mk_fn43(&((*v0)), v1, v2);
    v24 = v23;
    return v24;
}
static mk_a2_uint32_t mk_fn9(mk_s0 *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, mk_a16_uint32_t *v5) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL mk_a2_uint32_t v9, v36;
    MK_UNUSED_LOCAL mk_a2_uint64_t v27, v28;
    MK_UNUSED_LOCAL uint32_t v6, v15, v17, v34, v35;
    MK_UNUSED_LOCAL uint64_t v7, v10, v11, v12, v14, v16, v30, v32, v33;
    MK_UNUSED_LOCAL uint8_t v8, v13, v20, v21, v22, v23, v24, v25, v26;
    v6 = (*v0).f7;
    v7 = mk_i_narrow((uint64_t)(v6), 64);
    v8 = ((uint64_t)(v7) > (uint64_t)(UINT64_C(16)));
    if (v8) {
        v9 = (mk_a2_uint32_t){ .data = { UINT64_C(17), UINT64_C(0) } };
        return v9;
    }
    v10 = UINT64_C(0);
    v11 = UINT64_C(0);
    v12 = UINT64_C(0);
    for (;;) {
        v13 = ((uint64_t)(v12) < (uint64_t)(v7));
        if (!(v13)) break;
        v14 = (v12) % UINT64_C(16);
        v15 = (*v0).f4.data[v14];
        v16 = (v12) % UINT64_C(16);
        v17 = (*v0).f5.data[v16];
        v20 = ((uint64_t)(v1) <= (uint64_t)(v15));
        if (v20) {
            v22 = ((uint64_t)(v15) <= (uint64_t)(v2));
            v21 = v22;
        }
        else {
            v21 = 0;
        }
        if (v21) {
            v24 = ((uint64_t)(v17) < (uint64_t)(v3));
            if (v24) {
                v25 = 1;
            }
            else {
                v26 = ((uint64_t)(v17) > (uint64_t)(v4));
                v25 = v26;
            }
            v23 = v25;
        }
        else {
            v23 = 0;
        }
        if (v23) {
            v27 = mk_fn46(&((*v5)), v10, v11, v3, v4, v17);
            v28 = v27;
            v30 = v28.data[0];
            v10 = v30;
            v32 = v28.data[1];
            v11 = v32;
        }
        else {
        }
        v33 = mk_i_narrow((uint64_t)(v12) + (uint64_t)(UINT64_C(1)), 64);
        v12 = v33;
    }
    v34 = mk_i_narrow((uint64_t)(v10), 32);
    v35 = mk_i_narrow((uint64_t)(v11), 32);
    v36 = (mk_a2_uint32_t){ .data = { v34, v35 } };
    return v36;
}
static uint8_t mk_fn10(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t *v4, uint32_t *v5) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint32_t v16, v18, v19, v21, v23, v24;
    MK_UNUSED_LOCAL uint8_t v6, v7, v8, v9, v10, v11, v12, v13, v14, v15, v17, v20, v22;
    v6 = ((uint64_t)(v0) > (uint64_t)(UINT64_C(2)));
    if (v6) {
        v7 = 1;
    }
    else {
        v8 = ((uint64_t)(v2) > (uint64_t)(UINT64_C(2)));
        v7 = v8;
    }
    if (v7) {
        return UINT64_C(0);
    }
    v9 = ((v0) == (UINT64_C(2)));
    if (v9) {
        v11 = ((v1) == (UINT64_C(4294967295)));
        v10 = v11;
    }
    else {
        v10 = 0;
    }
    if (v10) {
        return UINT64_C(0);
    }
    v12 = ((v2) == (UINT64_C(2)));
    if (v12) {
        v14 = ((v3) == (UINT64_C(0)));
        v13 = v14;
    }
    else {
        v13 = 0;
    }
    if (v13) {
        return UINT64_C(0);
    }
    v15 = ((v0) == (UINT64_C(0)));
    if (v15) {
        v16 = UINT64_C(0);
    }
    else {
        v17 = ((v0) == (UINT64_C(1)));
        if (v17) {
            v18 = v1;
        }
        else {
            v18 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 32);
        }
        v16 = v18;
    }
    v19 = v16;
    v20 = ((v2) == (UINT64_C(0)));
    if (v20) {
        v21 = UINT64_C(4294967295);
    }
    else {
        v22 = ((v2) == (UINT64_C(1)));
        if (v22) {
            v23 = v3;
        }
        else {
            v23 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 32);
        }
        v21 = v23;
    }
    v24 = v21;
    (*v4) = v19;
    (*v5) = v24;
    return UINT64_C(1);
}
static uint32_t mk_fn11(uint64_t v0, uint64_t v1, uint32_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v8, v9, v10, v11;
    MK_UNUSED_LOCAL uint8_t v4, v5, v6, v7;
    v4 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(256)));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = ((uint64_t)(v0) > (uint64_t)(v1));
        v5 = v6;
    }
    if (v5) {
        return UINT64_C(0);
    }
    v7 = ((uint64_t)(v2) <= (uint64_t)(v3));
    if (v7) {
        v8 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(v2), 32);
    }
    else {
        v8 = UINT64_C(0);
    }
    v9 = v8;
    v10 = mk_i_udivrem(v9, UINT64_C(2), 0);
    v11 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 32);
    return v11;
}
static uint8_t mk_fn12(uint32_t v0, uint32_t v1, uint32_t *v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    v3 = ((uint64_t)(v0) <= (uint64_t)(v1));
    if (v3) {
        v4 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(v0), 32);
    }
    else {
        v4 = UINT64_C(0);
    }
    v5 = v4;
    v6 = ((uint64_t)(v5) >= (uint64_t)((*v2)));
    if (v6) {
        return UINT64_C(0);
    }
    (*v2) = v5;
    return UINT64_C(1);
}
static mk_unit mk_fn13(mk_slice_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v10;
    MK_UNUSED_LOCAL uint64_t v4, v6, v7, v8, v9, v11;
    MK_UNUSED_LOCAL uint8_t v5;
    v4 = v2;
    if (v1 < v4 && UINT64_C(1) <= (*v0).len && v4 <= (*v0).len - UINT64_C(1) && v4 <= (*v0).len && mk_bulk_backcopy32(((*v0).data + (UINT64_C(1) + v1)), ((*v0).data + v1), v4 - v1, NULL)) v4 = v1;
    for (;;) {
        v5 = ((uint64_t)(v4) > (uint64_t)(v1));
        if (!(v5)) break;
        v6 = mk_i_narrow((uint64_t)(v4) - (uint64_t)(UINT64_C(1)), 64);
        v4 = v6;
        v7 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v8 = ((v7) < (*v0).len ? (v7) : (v7) % ((*v0).len + ((*v0).len == 0)));
        v9 = ((v4) < (*v0).len ? (v4) : (v4) % ((*v0).len + ((*v0).len == 0)));
        v10 = (*v0).data[v9];
        (*v0).data[v8] = v10;
    }
    v11 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    (*v0).data[v11] = v3;
    return (mk_unit){0};
}
static mk_unit mk_fn14(mk_slice_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v9;
    MK_UNUSED_LOCAL uint64_t v4, v6, v7, v8, v10, v11;
    MK_UNUSED_LOCAL uint8_t v5;
    v4 = v1;
    if (v4 < v2 && v2 <= (*v0).len && UINT64_C(1) <= (*v0).len && v2 <= (*v0).len - UINT64_C(1) && mk_bulk_copy32(((*v0).data + v4), ((*v0).data + (UINT64_C(1) + v4)), v2 - v4, NULL)) v4 = v2;
    for (;;) {
        v5 = ((uint64_t)(v4) < (uint64_t)(v2));
        if (!(v5)) break;
        v6 = ((v4) < (*v0).len ? (v4) : (v4) % ((*v0).len + ((*v0).len == 0)));
        v7 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v8 = ((v7) < (*v0).len ? (v7) : (v7) % ((*v0).len + ((*v0).len == 0)));
        v9 = (*v0).data[v8];
        (*v0).data[v6] = v9;
        v10 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v4 = v10;
    }
    v11 = ((v2) < (*v0).len ? (v2) : (v2) % ((*v0).len + ((*v0).len == 0)));
    (*v0).data[v11] = v3;
    return (mk_unit){0};
}
static uint32_t mk_fn15(uint32_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint32_t v3;
    (void)&v3;
    v2 = ((uint64_t)(v0) < (uint64_t)(v1));
    if (v2) {
        v3 = v0;
    }
    else {
        v3 = v1;
    }
    return v3;
}
static uint32_t mk_fn16(uint32_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint32_t v3;
    (void)&v3;
    v2 = ((uint64_t)(v0) > (uint64_t)(v1));
    if (v2) {
        v3 = v0;
    }
    else {
        v3 = v1;
    }
    return v3;
}
static uint32_t mk_fn17(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint32_t v5;
    (void)&v5;
    uint32_t v7;
    (void)&v7;
    uint8_t v8;
    (void)&v8;
    uint32_t v9;
    (void)&v9;
    v5 = mk_fn15(v0, v2);
    v7 = mk_fn16(v1, v3);
    v8 = ((uint64_t)(v7) > (uint64_t)(v5));
    if (v8) {
        v9 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(v5), 32);
    }
    else {
        v9 = UINT64_C(0);
    }
    return v9;
}
static inline __attribute__((always_inline)) mk_unit mk_fn18(mk_slice_uint32_t *v0, mk_slice_uint32_t *v1, mk_slice_uint32_t *v2, uint64_t v3) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint32_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v7, v10, v12, v15, v18;
    MK_UNUSED_LOCAL uint64_t v4, v6, v8, v9, v11, v13, v14, v19, v20;
    MK_UNUSED_LOCAL uint8_t v5;
    v4 = UINT64_C(0);
    if ((UINT64_C(1) <= v0->len && v3 <= v0->len - UINT64_C(1)) && (UINT64_C(1) <= v1->len && v3 <= v1->len - UINT64_C(1)) && v3 <= v0->len && v3 <= v1->len) {
        MK_UNROLL_LOOP
        for (;;) {
            v5 = ((uint64_t)(v4) < (uint64_t)(v3));
            if (!(v5)) break;
            v6 = v4;
            v7 = (*v0).data[v6];
            v8 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
            v9 = v8;
            v10 = (*v0).data[v9];
            v11 = v4;
            v12 = (*v1).data[v11];
            v13 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
            v14 = v13;
            v15 = (*v1).data[v14];
            v18 = mk_fn17(v7, v12, v10, v15);
            v19 = ((v4) < (*v2).len ? (v4) : (v4) % ((*v2).len + ((*v2).len == 0)));
            (*v2).data[v19] = v18;
            v20 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
            v4 = v20;
        }
    }
    else {
        MK_UNROLL_LOOP
        for (;;) {
            v5 = ((uint64_t)(v4) < (uint64_t)(v3));
            if (!(v5)) break;
            v6 = ((v4) < (*v0).len ? (v4) : (v4) % ((*v0).len + ((*v0).len == 0)));
            v7 = (*v0).data[v6];
            v8 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
            v9 = ((v8) < (*v0).len ? (v8) : (v8) % ((*v0).len + ((*v0).len == 0)));
            v10 = (*v0).data[v9];
            v11 = ((v4) < (*v1).len ? (v4) : (v4) % ((*v1).len + ((*v1).len == 0)));
            v12 = (*v1).data[v11];
            v13 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
            v14 = ((v13) < (*v1).len ? (v13) : (v13) % ((*v1).len + ((*v1).len == 0)));
            v15 = (*v1).data[v14];
            v18 = mk_fn17(v7, v12, v10, v15);
            v19 = ((v4) < (*v2).len ? (v4) : (v4) % ((*v2).len + ((*v2).len == 0)));
            (*v2).data[v19] = v18;
            v20 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
            v4 = v20;
        }
    }
    return (mk_unit){0};
}
static uint32_t mk_fn19(mk_slice_uint32_t *v0, uint64_t v1) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    uint32_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint64_t v8;
    (void)&v8;
    v2 = UINT64_C(4294967295);
    v3 = UINT64_C(0);
    if (v1 <= v0->len) {
        for (;;) {
            v4 = ((uint64_t)(v3) < (uint64_t)(v1));
            if (!(v4)) break;
            v5 = v3;
            v6 = (*v0).data[v5];
            v7 = ((uint64_t)(v6) < (uint64_t)(v2));
            if (v7) {
                v2 = v6;
            }
            v8 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
            v3 = v8;
        }
    }
    else {
        for (;;) {
            v4 = ((uint64_t)(v3) < (uint64_t)(v1));
            if (!(v4)) break;
            v5 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
            v6 = (*v0).data[v5];
            v7 = ((uint64_t)(v6) < (uint64_t)(v2));
            if (v7) {
                v2 = v6;
            }
            v8 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
            v3 = v8;
        }
    }
    return v2;
}
static uint64_t mk_fn20(mk_slice_uint32_t *v0, uint64_t v1, uint32_t v2) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint64_t v8;
    (void)&v8;
    v3 = UINT64_C(0);
    if (v1 <= v0->len) {
        for (;;) {
            v4 = ((uint64_t)(v3) < (uint64_t)(v1));
            if (!(v4)) break;
            v5 = v3;
            v6 = (*v0).data[v5];
            v7 = ((v6) == (v2));
            if (v7) {
                return v3;
            }
            v8 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
            v3 = v8;
        }
    }
    else {
        for (;;) {
            v4 = ((uint64_t)(v3) < (uint64_t)(v1));
            if (!(v4)) break;
            v5 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
            v6 = (*v0).data[v5];
            v7 = ((v6) == (v2));
            if (v7) {
                return v3;
            }
            v8 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
            v3 = v8;
        }
    }
    return v1;
}
static uint64_t mk_fn21(mk_slice_uint32_t *v0, uint64_t v1) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    uint32_t v3;
    (void)&v3;
    uint64_t v5;
    (void)&v5;
    v3 = mk_fn19(&((*v0)), v1);
    v5 = mk_fn20(&((*v0)), v1, v3);
    return v5;
}
static mk_a2_uint32_t mk_fn22(mk_a64_uint32_t *v0, mk_a64_uint32_t *v1, uint64_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL mk_a2_uint32_t v42, v45, v48;
    MK_UNUSED_LOCAL mk_a64_uint32_t v4;
    MK_UNUSED_LOCAL uint32_t v6, v7, v11, v14, v15, v20, v22, v23, v27, v29, v39, v40, v41, v44, v46, v47;
    MK_UNUSED_LOCAL uint64_t v9, v10, v12, v13, v16, v17, v19, v21, v25, v26, v34;
    MK_UNUSED_LOCAL uint8_t v8, v18, v30, v31, v32, v33, v35, v36, v37, v38, v43;
    for (size_t i = 0; i < 64; ++i) {
        v4.data[i] = UINT64_C(0);
    }
    (void)mk_fn18(&(mk_slice_uint32_t){ .data = (*v0).data, .len = UINT64_C(64) }, &(mk_slice_uint32_t){ .data = (*v1).data, .len = UINT64_C(64) }, &(mk_slice_uint32_t){ .data = v4.data, .len = UINT64_C(64) }, UINT64_C(63));
    v6 = UINT64_C(4294967295);
    v7 = UINT64_C(4294967295);
    v8 = ((uint64_t)(v2) > (uint64_t)(UINT64_C(0)));
    if (v8) {
        v9 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
        v10 = (v9) % UINT64_C(64);
        v11 = (*v0).data[v10];
        v12 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
        v13 = (v12) % UINT64_C(64);
        v14 = (*v1).data[v13];
        v15 = mk_fn17(v11, v14, v3, v3);
        v6 = v15;
        v16 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
        v17 = (v16) % UINT64_C(64);
        v4.data[v17] = UINT64_C(4294967295);
    }
    v18 = ((uint64_t)(v2) < (uint64_t)(UINT64_C(64)));
    if (v18) {
        v19 = (v2) % UINT64_C(64);
        v20 = (*v0).data[v19];
        v21 = (v2) % UINT64_C(64);
        v22 = (*v1).data[v21];
        v23 = mk_fn17(v3, v3, v20, v22);
        v7 = v23;
    }
    v25 = mk_fn21(&(mk_slice_uint32_t){ .data = v4.data, .len = UINT64_C(64) }, UINT64_C(63));
    v26 = (v25) % UINT64_C(64);
    v27 = v4.data[v26];
    v29 = mk_fn15(v6, v7);
    v30 = ((uint64_t)(v29) < (uint64_t)(v27));
    if (v30) {
        v31 = 1;
    }
    else {
        v32 = ((v29) == (v27));
        if (v32) {
            v34 = mk_i_narrow((uint64_t)(v25) + (uint64_t)(UINT64_C(1)), 64);
            v35 = ((uint64_t)(v2) <= (uint64_t)(v34));
            v33 = v35;
        }
        else {
            v33 = 0;
        }
        v31 = v33;
    }
    if (v31) {
        v36 = ((uint64_t)(v2) > (uint64_t)(UINT64_C(0)));
        if (v36) {
            v38 = ((uint64_t)(v6) <= (uint64_t)(v7));
            v37 = v38;
        }
        else {
            v37 = 0;
        }
        if (v37) {
            v40 = mk_i_narrow((uint64_t)(v2), 32);
            v39 = mk_i_narrow((uint64_t)(v40) - (uint64_t)(UINT64_C(1)), 32);
        }
        else {
            v39 = mk_i_narrow((uint64_t)(v2), 32);
        }
        v41 = v39;
        v42 = (mk_a2_uint32_t){ .data = { v41, v29 } };
        return v42;
    }
    v43 = ((uint64_t)(v25) < (uint64_t)(v2));
    if (v43) {
        v44 = mk_i_narrow((uint64_t)(v25), 32);
        v45 = (mk_a2_uint32_t){ .data = { v44, v27 } };
        return v45;
    }
    v46 = mk_i_narrow((uint64_t)(v25), 32);
    v47 = mk_i_narrow((uint64_t)(v46) + (uint64_t)(UINT64_C(1)), 32);
    v48 = (mk_a2_uint32_t){ .data = { v47, v27 } };
    return v48;
}
static uint32_t mk_fn23(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2, uint64_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint32_t v8;
    (void)&v8;
    uint64_t v9;
    (void)&v9;
    uint64_t v10;
    (void)&v10;
    v4 = ((uint64_t)(v3) < (uint64_t)(v1));
    if (v4) {
        v6 = (v3) % UINT64_C(64);
        v5 = (*v0).data[v6];
    }
    else {
        v7 = ((v3) == (v1));
        if (v7) {
            v8 = v2;
        }
        else {
            v9 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
            v10 = (v9) % UINT64_C(64);
            v8 = (*v0).data[v10];
        }
        v5 = v8;
    }
    return v5;
}
static uint32_t mk_fn24(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2, uint64_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    uint32_t v7;
    (void)&v7;
    v4 = mk_fn23(&((*v0)), v1, v2, v3);
    v5 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
    v6 = mk_fn23(&((*v0)), v1, v2, v5);
    v7 = mk_fn15(v4, v6);
    return v7;
}
static uint32_t mk_fn25(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2, uint64_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    uint32_t v7;
    (void)&v7;
    v4 = mk_fn23(&((*v0)), v1, v2, v3);
    v5 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
    v6 = mk_fn23(&((*v0)), v1, v2, v5);
    v7 = mk_fn16(v4, v6);
    return v7;
}
static mk_unit mk_fn26(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2, uint64_t v3, uint32_t v4) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    uint64_t v8;
    (void)&v8;
    uint8_t v9;
    (void)&v9;
    uint64_t v10;
    (void)&v10;
    v5 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
    v6 = ((uint64_t)(v5) < (uint64_t)(v1));
    if (v6) {
        v7 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
        v8 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(UINT64_C(1)), 64);
        (void)mk_fn14(&(mk_slice_uint32_t){ .data = (*v0).data, .len = UINT64_C(64) }, v7, v8, v2);
    }
    else {
        v9 = ((uint64_t)(v3) > (uint64_t)(v1));
        if (v9) {
            (void)mk_fn13(&(mk_slice_uint32_t){ .data = (*v0).data, .len = UINT64_C(64) }, v1, v3, v2);
        }
    }
    v10 = (v3) % UINT64_C(64);
    (*v0).data[v10] = v4;
    return (mk_unit){0};
}
static mk_a2_uint32_t mk_fn27(mk_s0 *v0, uint64_t v1, uint32_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL mk_a2_uint32_t v4, v5;
    MK_UNUSED_LOCAL uint32_t v7, v10, v13, v15, v17;
    MK_UNUSED_LOCAL uint64_t v8, v11;
    v4 = mk_fn22(&((*v0).f2), &((*v0).f3), v1, v3);
    v5 = v4;
    v7 = v5.data[0];
    v8 = mk_i_narrow((uint64_t)(v7), 64);
    v10 = mk_fn23(&((*v0).f0), v1, v2, v8);
    v11 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(UINT64_C(1)), 64);
    v13 = mk_fn23(&((*v0).f1), v1, v2, v11);
    v15 = mk_fn24(&((*v0).f2), v1, v3, v8);
    v17 = mk_fn25(&((*v0).f3), v1, v3, v8);
    (void)mk_fn26(&((*v0).f0), v1, v2, v8, v10);
    (void)mk_fn26(&((*v0).f1), v1, v2, v8, v13);
    (void)mk_fn26(&((*v0).f2), v1, v3, v8, v15);
    (void)mk_fn26(&((*v0).f3), v1, v3, v8, v17);
    return v5;
}
static inline __attribute__((always_inline)) uint64_t mk_fn28(mk_slice_uint32_t *v0, uint64_t v1, uint32_t v2) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v7;
    MK_UNUSED_LOCAL uint64_t v3, v4, v6, v9, v10;
    MK_UNUSED_LOCAL uint8_t v5, v8;
    v3 = UINT64_C(0);
    v4 = UINT64_C(0);
    if (v4 < v1 && v1 <= (*v0).len && v1 - v4 <= (uint64_t)(UINT64_C(18446744073709551615) - v3)) {
        while (v4 < v1) {
            uint64_t remaining = v1 - v4;
            uint32_t width = remaining > UINT32_MAX ? UINT32_MAX : (uint32_t)remaining;
            uint32_t matches = 0;
            for (uint32_t k = 0; k < width; ++k) matches += ((uint64_t)((*v0).data[v4 + k]) < (uint64_t)(v2));
            if (matches) {
                v9 = v3 + matches;
            }
            v3 += matches;
            v4 += width;
        }
        v4 = v1 - 1;
        v6 = ((v4) < (*v0).len ? (v4) : (v4) % ((*v0).len + ((*v0).len == 0)));
        v7 = (*v0).data[v6];
        v8 = ((uint64_t)(v7) < (uint64_t)(v2));
        v10 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v4 = v10;
    }
    MK_UNROLL_LOOP
    for (;;) {
        v5 = ((uint64_t)(v4) < (uint64_t)(v1));
        if (!(v5)) break;
        v6 = ((v4) < (*v0).len ? (v4) : (v4) % ((*v0).len + ((*v0).len == 0)));
        v7 = (*v0).data[v6];
        v8 = ((uint64_t)(v7) < (uint64_t)(v2));
        if (v8) {
            v9 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
            v3 = v9;
        }
        v10 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v4 = v10;
    }
    return v3;
}
static uint64_t mk_fn29(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint32_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    uint32_t v9;
    (void)&v9;
    uint8_t v10;
    (void)&v10;
    uint64_t v11;
    (void)&v11;
    v4 = (*v0).data[0];
    v5 = ((uint64_t)(v4) < (uint64_t)(v2));
    if (v5) {
        v6 = UINT64_C(1);
    }
    else {
        v6 = UINT64_C(0);
    }
    v7 = v6;
    v9 = (*v0).data[1];
    v10 = ((uint64_t)(v9) < (uint64_t)(v2));
    if (v10) {
        v11 = UINT64_C(2);
    }
    else {
        v11 = v7;
    }
    return v11;
}
static uint64_t mk_fn30(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v7;
    (void)&v7;
    uint64_t v9;
    (void)&v9;
    v3 = ((uint64_t)(v1) < (uint64_t)(UINT64_C(3)));
    if (v3) {
        v4 = mk_fn29(&((*v0)), v1, v2);
        return v4;
    }
    v5 = ((uint64_t)(v1) <= (uint64_t)(UINT64_C(8)));
    if (v5) {
        v7 = mk_fn28(&(mk_slice_uint32_t){ .data = (*v0).data, .len = UINT64_C(64) }, UINT64_C(8), v2);
        return v7;
    }
    v9 = mk_fn28(&(mk_slice_uint32_t){ .data = (*v0).data, .len = UINT64_C(64) }, UINT64_C(64), v2);
    return v9;
}
static uint8_t mk_fn31(uint32_t v0, uint32_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v5, v7, v8, v12;
    MK_UNUSED_LOCAL uint64_t v11, v13, v14;
    MK_UNUSED_LOCAL uint8_t v3, v4, v6, v9, v10, v15;
    v3 = ((uint64_t)(v1) > (uint64_t)(v2));
    if (v3) {
        return 0;
    }
    v4 = ((uint64_t)(v0) < (uint64_t)(v1));
    if (v4) {
        v5 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(v0), 32);
    }
    else {
        v6 = ((uint64_t)(v0) > (uint64_t)(v2));
        if (v6) {
            v7 = mk_i_narrow((uint64_t)(v0) - (uint64_t)(v2), 32);
        }
        else {
            v7 = UINT64_C(0);
        }
        v5 = v7;
    }
    v8 = v5;
    v9 = ((uint64_t)(v8) > (uint64_t)(UINT64_C(4096)));
    if (v9) {
        v11 = mk_i_narrow((uint64_t)(v8), 64);
        v12 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(v1), 32);
        v13 = mk_i_narrow((uint64_t)(v12), 64);
        v14 = mk_i_narrow((uint64_t)(UINT64_C(4)) * (uint64_t)(v13), 64);
        v15 = ((uint64_t)(v11) > (uint64_t)(v14));
        v10 = v15;
    }
    else {
        v10 = 0;
    }
    return v10;
}
static mk_unit mk_fn32(mk_a64_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)mk_fn13(&(mk_slice_uint32_t){ .data = (*v0).data, .len = UINT64_C(64) }, v2, v1, v3);
    return (mk_unit){0};
}
static mk_unit mk_fn33(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    v3 = (v1) % UINT64_C(64);
    v4 = (*v0).data[v3];
    v5 = ((uint64_t)(v2) >= (uint64_t)(v4));
    if (v5) {
        return (mk_unit){0};
    }
    v6 = (v1) % UINT64_C(64);
    (*v0).data[v6] = v2;
    return (mk_unit){0};
}
static mk_unit mk_fn34(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    v3 = (v1) % UINT64_C(64);
    v4 = (*v0).data[v3];
    v5 = ((uint64_t)(v2) <= (uint64_t)(v4));
    if (v5) {
        return (mk_unit){0};
    }
    v6 = (v1) % UINT64_C(64);
    (*v0).data[v6] = v2;
    return (mk_unit){0};
}
static mk_unit mk_fn35(mk_s0 *v0, uint64_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)mk_fn33(&((*v0).f2), v1, v2);
    (void)mk_fn34(&((*v0).f3), v1, v2);
    return (mk_unit){0};
}
static mk_unit mk_fn36(mk_s0 *v0, uint32_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint32_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    uint32_t v7;
    (void)&v7;
    uint32_t v8;
    (void)&v8;
    v3 = (*v0).f7;
    v4 = mk_i_narrow((uint64_t)(v3), 64);
    v5 = (v4) % UINT64_C(16);
    (*v0).f4.data[v5] = v1;
    v6 = (v4) % UINT64_C(16);
    (*v0).f5.data[v6] = v2;
    v7 = (*v0).f7;
    v8 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(1)), 32);
    (*v0).f7 = v8;
    return (mk_unit){0};
}
static inline __attribute__((always_inline)) uint64_t mk_fn37(mk_slice_uint32_t *v0, uint64_t v1, uint32_t v2) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v7;
    MK_UNUSED_LOCAL uint64_t v3, v4, v6, v9, v10;
    MK_UNUSED_LOCAL uint8_t v5, v8;
    v3 = UINT64_C(0);
    v4 = UINT64_C(0);
    if (v4 < v1 && v1 <= (*v0).len && v1 - v4 <= (uint64_t)(UINT64_C(18446744073709551615) - v3)) {
        while (v4 < v1) {
            uint64_t remaining = v1 - v4;
            uint32_t width = remaining > UINT32_MAX ? UINT32_MAX : (uint32_t)remaining;
            uint32_t matches = 0;
            for (uint32_t k = 0; k < width; ++k) matches += ((uint64_t)((*v0).data[v4 + k]) <= (uint64_t)(v2));
            if (matches) {
                v9 = v3 + matches;
            }
            v3 += matches;
            v4 += width;
        }
        v4 = v1 - 1;
        v6 = ((v4) < (*v0).len ? (v4) : (v4) % ((*v0).len + ((*v0).len == 0)));
        v7 = (*v0).data[v6];
        v8 = ((uint64_t)(v7) <= (uint64_t)(v2));
        v10 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v4 = v10;
    }
    MK_UNROLL_LOOP
    for (;;) {
        v5 = ((uint64_t)(v4) < (uint64_t)(v1));
        if (!(v5)) break;
        v6 = ((v4) < (*v0).len ? (v4) : (v4) % ((*v0).len + ((*v0).len == 0)));
        v7 = (*v0).data[v6];
        v8 = ((uint64_t)(v7) <= (uint64_t)(v2));
        if (v8) {
            v9 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
            v3 = v9;
        }
        v10 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v4 = v10;
    }
    return v3;
}
static mk_a2_uint32_t mk_fn38(mk_slice_uint32_t *v0, mk_slice_uint32_t *v1, uint64_t v2, uint64_t v3) {
    mk_slice_uint32_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint32_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL mk_a2_uint32_t v15;
    MK_UNUSED_LOCAL uint32_t v4, v5, v9, v11;
    MK_UNUSED_LOCAL uint64_t v6, v8, v10, v14;
    MK_UNUSED_LOCAL uint8_t v7, v12, v13;
    v4 = UINT64_C(4294967295);
    v5 = UINT64_C(0);
    v6 = v2;
    if (v3 <= v0->len && v3 <= v1->len) {
        for (;;) {
            v7 = ((uint64_t)(v6) < (uint64_t)(v3));
            if (!(v7)) break;
            v8 = v6;
            v9 = (*v0).data[v8];
            v10 = v6;
            v11 = (*v1).data[v10];
            v12 = ((uint64_t)(v9) < (uint64_t)(v4));
            if (v12) {
                v4 = v9;
            }
            v13 = ((uint64_t)(v11) > (uint64_t)(v5));
            if (v13) {
                v5 = v11;
            }
            v14 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);
            v6 = v14;
        }
    }
    else {
        for (;;) {
            v7 = ((uint64_t)(v6) < (uint64_t)(v3));
            if (!(v7)) break;
            v8 = ((v6) < (*v0).len ? (v6) : (v6) % ((*v0).len + ((*v0).len == 0)));
            v9 = (*v0).data[v8];
            v10 = ((v6) < (*v1).len ? (v6) : (v6) % ((*v1).len + ((*v1).len == 0)));
            v11 = (*v1).data[v10];
            v12 = ((uint64_t)(v9) < (uint64_t)(v4));
            if (v12) {
                v4 = v9;
            }
            v13 = ((uint64_t)(v11) > (uint64_t)(v5));
            if (v13) {
                v5 = v11;
            }
            v14 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);
            v6 = v14;
        }
    }
    v15 = (mk_a2_uint32_t){ .data = { v4, v5 } };
    return v15;
}
static uint32_t mk_fn39(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, uint32_t v5) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint32_t v7;
    (void)&v7;
    uint32_t v8;
    (void)&v8;
    uint8_t v9;
    (void)&v9;
    uint32_t v10;
    (void)&v10;
    v6 = ((uint64_t)(v2) <= (uint64_t)(v1));
    if (v6) {
        v7 = v4;
    }
    else {
        v7 = v5;
    }
    v8 = v7;
    v9 = ((uint64_t)(v0) <= (uint64_t)(v3));
    if (v9) {
        v10 = v8;
    }
    else {
        v10 = v5;
    }
    return v10;
}
static mk_a2_uint32_t mk_fn40(mk_s0 *v0, uint64_t v1, uint32_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint64_t v7;
    (void)&v7;
    uint8_t v8;
    (void)&v8;
    mk_a2_uint32_t v9;
    (void)&v9;
    mk_a2_uint32_t v10;
    (void)&v10;
    mk_a2_uint32_t v11;
    (void)&v11;
    v4 = (*v0).f6;
    v5 = mk_i_narrow((uint64_t)(v4), 64);
    v7 = mk_fn41(&((*v0).f0), v5, v3);
    v8 = ((uint64_t)(v7) <= (uint64_t)(v1));
    if (v8) {
        v9 = (mk_a2_uint32_t){ .data = { UINT64_C(4294967295), UINT64_C(0) } };
        return v9;
    }
    v10 = mk_fn38(&(mk_slice_uint32_t){ .data = (*v0).f2.data, .len = UINT64_C(64) }, &(mk_slice_uint32_t){ .data = (*v0).f3.data, .len = UINT64_C(64) }, v1, v7);
    v11 = v10;
    return v11;
}
static uint64_t mk_fn41(mk_a64_uint32_t *v0, uint64_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    uint64_t v9;
    (void)&v9;
    uint8_t v10;
    (void)&v10;
    uint64_t v11;
    (void)&v11;
    v3 = ((uint64_t)(v1) <= (uint64_t)(UINT64_C(8)));
    if (v3) {
        v5 = mk_fn37(&(mk_slice_uint32_t){ .data = (*v0).data, .len = UINT64_C(64) }, UINT64_C(8), v2);
        v6 = ((uint64_t)(v5) > (uint64_t)(v1));
        if (v6) {
            v7 = v1;
        }
        else {
            v7 = v5;
        }
        return v7;
    }
    v9 = mk_fn37(&(mk_slice_uint32_t){ .data = (*v0).data, .len = UINT64_C(64) }, UINT64_C(64), v2);
    v10 = ((uint64_t)(v9) > (uint64_t)(v1));
    if (v10) {
        v11 = v1;
    }
    else {
        v11 = v9;
    }
    return v11;
}
static mk_a2_uint32_t mk_fn42(mk_s0 *v0, uint32_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL mk_a2_uint32_t v10, v47;
    MK_UNUSED_LOCAL uint32_t v4, v8, v12, v14, v16, v18, v20, v22, v24, v26, v28, v30, v32, v34, v36, v38;
    MK_UNUSED_LOCAL uint32_t v40, v42, v44, v46;
    MK_UNUSED_LOCAL uint8_t v5, v6, v9;
    v4 = (*v0).f1.data[1];
    v5 = ((uint64_t)(v1) > (uint64_t)(v4));
    if (v5) {
        v6 = 1;
    }
    else {
        v8 = (*v0).f0.data[0];
        v9 = ((uint64_t)(v8) > (uint64_t)(v2));
        v6 = v9;
    }
    if (v6) {
        v10 = (mk_a2_uint32_t){ .data = { UINT64_C(4294967295), UINT64_C(0) } };
        return v10;
    }
    v12 = (*v0).f0.data[0];
    v14 = (*v0).f1.data[0];
    v16 = (*v0).f2.data[0];
    v18 = mk_fn39(v12, v14, v1, v2, v16, UINT64_C(4294967295));
    v20 = (*v0).f0.data[1];
    v22 = (*v0).f1.data[1];
    v24 = (*v0).f2.data[1];
    v26 = mk_fn39(v20, v22, v1, v2, v24, UINT64_C(4294967295));
    v28 = (*v0).f0.data[0];
    v30 = (*v0).f1.data[0];
    v32 = (*v0).f3.data[0];
    v34 = mk_fn39(v28, v30, v1, v2, v32, UINT64_C(0));
    v36 = (*v0).f0.data[1];
    v38 = (*v0).f1.data[1];
    v40 = (*v0).f3.data[1];
    v42 = mk_fn39(v36, v38, v1, v2, v40, UINT64_C(0));
    v44 = mk_fn15(v18, v26);
    v46 = mk_fn16(v34, v42);
    v47 = (mk_a2_uint32_t){ .data = { v44, v46 } };
    return v47;
}
static mk_a2_uint32_t mk_fn43(mk_s0 *v0, uint32_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL mk_a2_uint32_t v6, v16, v29, v30;
    MK_UNUSED_LOCAL uint32_t v3, v12, v23, v26, v28;
    MK_UNUSED_LOCAL uint64_t v4, v8, v10, v11, v18, v19, v22, v25, v27;
    MK_UNUSED_LOCAL uint8_t v5, v9, v13, v14, v15, v17, v20, v21, v24;
    v3 = (*v0).f6;
    v4 = mk_i_narrow((uint64_t)(v3), 64);
    v5 = ((uint64_t)(v4) < (uint64_t)(UINT64_C(3)));
    if (v5) {
        v6 = mk_fn42(&((*v0)), v1, v2);
        return v6;
    }
    v8 = mk_fn30(&((*v0).f1), v4, v1);
    v9 = ((uint64_t)(v8) < (uint64_t)(UINT64_C(63)));
    if (v9) {
        v10 = v8;
    }
    else {
        v10 = UINT64_C(63);
    }
    v11 = (v10) % UINT64_C(64);
    v12 = (*v0).f0.data[v11];
    v13 = ((uint64_t)(v12) > (uint64_t)(v2));
    if (v13) {
        v14 = 1;
    }
    else {
        v15 = ((uint64_t)(v8) >= (uint64_t)(v4));
        v14 = v15;
    }
    if (v14) {
        v16 = (mk_a2_uint32_t){ .data = { UINT64_C(4294967295), UINT64_C(0) } };
        return v16;
    }
    v17 = ((uint64_t)(v8) < (uint64_t)(UINT64_C(63)));
    if (v17) {
        v18 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(UINT64_C(1)), 64);
    }
    else {
        v18 = v8;
    }
    v19 = v18;
    v20 = ((v8) == (v19));
    if (v20) {
        v21 = 1;
    }
    else {
        v22 = (v19) % UINT64_C(64);
        v23 = (*v0).f0.data[v22];
        v24 = ((uint64_t)(v23) > (uint64_t)(v2));
        v21 = v24;
    }
    if (v21) {
        v25 = (v8) % UINT64_C(64);
        v26 = (*v0).f2.data[v25];
        v27 = (v8) % UINT64_C(64);
        v28 = (*v0).f3.data[v27];
        v29 = (mk_a2_uint32_t){ .data = { v26, v28 } };
        return v29;
    }
    v30 = mk_fn40(&((*v0)), v8, v1, v2);
    return v30;
}
static uint64_t mk_fn44(mk_a16_uint32_t *v0, uint64_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v8;
    MK_UNUSED_LOCAL uint64_t v3, v6, v7, v10;
    MK_UNUSED_LOCAL uint8_t v4, v5, v9;
    v3 = v1;
    for (;;) {
        v4 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(0)));
        if (v4) {
            v6 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
            v7 = (v6) % UINT64_C(16);
            v8 = (*v0).data[v7];
            v9 = ((uint64_t)(v8) > (uint64_t)(v2));
            v5 = v9;
        }
        else {
            v5 = 0;
        }
        if (!(v5)) break;
        v10 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
        v3 = v10;
    }
    return v3;
}
static mk_unit mk_fn45(mk_a16_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v9;
    MK_UNUSED_LOCAL uint64_t v4, v6, v7, v8, v10, v11;
    MK_UNUSED_LOCAL uint8_t v5;
    v4 = v1;
    for (;;) {
        v5 = ((uint64_t)(v4) > (uint64_t)(v2));
        if (!(v5)) break;
        v6 = (v4) % UINT64_C(16);
        v7 = mk_i_narrow((uint64_t)(v4) - (uint64_t)(UINT64_C(1)), 64);
        v8 = (v7) % UINT64_C(16);
        v9 = (*v0).data[v8];
        (*v0).data[v6] = v9;
        v10 = mk_i_narrow((uint64_t)(v4) - (uint64_t)(UINT64_C(1)), 64);
        v4 = v10;
    }
    v11 = (v2) % UINT64_C(16);
    (*v0).data[v11] = v3;
    return (mk_unit){0};
}
static mk_a2_uint64_t mk_fn46(mk_a16_uint32_t *v0, uint64_t v1, uint64_t v2, uint32_t v3, uint32_t v4, uint32_t v5) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL mk_a2_uint64_t v14, v23;
    MK_UNUSED_LOCAL uint32_t v12;
    MK_UNUSED_LOCAL uint64_t v7, v10, v11, v16, v17, v22;
    MK_UNUSED_LOCAL uint8_t v8, v9, v13, v15;
    v7 = mk_fn44(&((*v0)), v1, v5);
    v8 = ((uint64_t)(v7) > (uint64_t)(UINT64_C(0)));
    if (v8) {
        v10 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(UINT64_C(1)), 64);
        v11 = (v10) % UINT64_C(16);
        v12 = (*v0).data[v11];
        v13 = ((v12) == (v5));
        v9 = v13;
    }
    else {
        v9 = 0;
    }
    if (v9) {
        v14 = (mk_a2_uint64_t){ .data = { v1, v2 } };
        return v14;
    }
    (void)mk_fn45(&((*v0)), v1, v7, v5);
    v15 = ((uint64_t)(v5) < (uint64_t)(v3));
    if (v15) {
        v16 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
    }
    else {
        v16 = v2;
    }
    v17 = v16;
    v22 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v23 = (mk_a2_uint64_t){ .data = { v22, v17 } };
    return v23;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
    (void)&mk_fn9;
    (void)&mk_fn10;
    (void)&mk_fn11;
    (void)&mk_fn12;
    (void)&mk_fn13;
    (void)&mk_fn14;
    (void)&mk_fn15;
    (void)&mk_fn16;
    (void)&mk_fn17;
    (void)&mk_fn18;
    (void)&mk_fn19;
    (void)&mk_fn20;
    (void)&mk_fn21;
    (void)&mk_fn22;
    (void)&mk_fn23;
    (void)&mk_fn24;
    (void)&mk_fn25;
    (void)&mk_fn26;
    (void)&mk_fn27;
    (void)&mk_fn28;
    (void)&mk_fn29;
    (void)&mk_fn30;
    (void)&mk_fn31;
    (void)&mk_fn32;
    (void)&mk_fn33;
    (void)&mk_fn34;
    (void)&mk_fn35;
    (void)&mk_fn36;
    (void)&mk_fn37;
    (void)&mk_fn38;
    (void)&mk_fn39;
    (void)&mk_fn40;
    (void)&mk_fn41;
    (void)&mk_fn42;
    (void)&mk_fn43;
    (void)&mk_fn44;
    (void)&mk_fn45;
    (void)&mk_fn46;
}
__attribute__((visibility("default"))) mk_a3_uint32_t makoto_6kasumi_5field_insert(mk_s0 *v0, uint64_t v1, uint32_t v2, uint32_t v3) {
    return mk_fn6(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) mk_a3_uint32_t makoto_6kasumi_5field_fit(mk_s0 *v0, uint32_t v1, uint32_t v2) {
    return mk_fn7(v0, v1, v2);
}
__attribute__((visibility("default"))) mk_a2_uint32_t makoto_6kasumi_5field_predict(const mk_s0 *v0, uint32_t v1, uint32_t v2) {
    return mk_fn8((mk_s0 *)v0, v1, v2);
}
__attribute__((visibility("default"))) mk_a2_uint32_t makoto_6kasumi_5field_windows(const mk_s0 *v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t v4, mk_a16_uint32_t *v5) {
    return mk_fn9((mk_s0 *)v0, v1, v2, v3, v4, v5);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5field_domain(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3, uint32_t *v4, uint32_t *v5) {
    return mk_fn10(v0, v1, v2, v3, v4, v5);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5field_allowance(uint64_t v0, uint64_t v1, uint32_t v2, uint32_t v3) {
    return mk_fn11(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5field_prefer(uint32_t v0, uint32_t v1, uint32_t *v2) {
    return mk_fn12(v0, v1, v2);
}
