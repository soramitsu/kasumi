/* Regenerate with python3 regenerate.py --write. Use the Rust ABI names. */
#define makoto_6kasumi_5model_lower kasumi_model_lower
#define makoto_6kasumi_5model_upper kasumi_model_upper
#define makoto_6kasumi_5model_span kasumi_model_span
#define makoto_6kasumi_5model_overlap kasumi_model_overlap
#define makoto_6kasumi_5model_distance kasumi_model_distance
#define makoto_6kasumi_5model_outlier kasumi_model_outlier
#define makoto_6kasumi_5model_merge_cost kasumi_model_merge_cost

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

#if defined(__clang__) || defined(__GNUC__)
#define MK_UNUSED_LOCAL __attribute__((unused))
#else
#define MK_UNUSED_LOCAL
#endif


typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");

static mk_unit mk_fn5(void);
static uint32_t mk_fn6(uint32_t v0, uint32_t v1);
static uint32_t mk_fn7(uint32_t v0, uint32_t v1);
static uint32_t mk_fn8(uint32_t v0, uint32_t v1);
static uint32_t mk_fn9(uint32_t v0, uint32_t v1);
static uint32_t mk_fn10(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3);
static uint32_t mk_fn11(uint32_t v0, uint32_t v1, uint32_t v2);
static uint32_t mk_fn12(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3);
static uint32_t mk_fn13(uint32_t v0, uint32_t v1, uint32_t v2);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}

static inline int64_t mk_i_signed(uint64_t x, unsigned width) {
    uint64_t mask = mk_i_mask(width);
    x &= mask;
    if (width < 64) {
        // Bias the unsigned word around zero. Both cast operands fit in int64_t.
        uint64_t sign = (mask >> 1) + 1;
        return (int64_t)(x ^ sign) - (int64_t)sign;
    }
    if (x > (mask >> 1)) return -1 - (int64_t)(mask - x);
    return (int64_t)x;
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint32_t mk_fn6(uint32_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v2 = ((uint64_t)(v0) <= (uint64_t)(v1));
    if (v2) {
        return v0;
    }
    return v1;
}
static uint32_t mk_fn7(uint32_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v2 = ((uint64_t)(v0) >= (uint64_t)(v1));
    if (v2) {
        return v0;
    }
    return v1;
}
static uint32_t mk_fn8(uint32_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint32_t v3;
    (void)&v3;
    v2 = ((uint64_t)(v0) > (uint64_t)(v1));
    if (v2) {
        return UINT64_C(0);
    }
    v3 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(v0), 32);
    return v3;
}
static uint32_t mk_fn9(uint32_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    uint32_t v8;
    (void)&v8;
    v2 = mk_i_narrow((uint64_t)(v0), 64);
    v3 = mk_i_narrow((uint64_t)(v1), 64);
    v4 = (mk_i_signed(v2, 64) >= mk_i_signed(v3, 64));
    if (v4) {
        v5 = UINT64_C(0);
    }
    else {
        v6 = mk_i_narrow((uint64_t)(v1), 64);
        v7 = mk_i_narrow((uint64_t)(v0), 64);
        v5 = mk_i_narrow((uint64_t)(v6) - (uint64_t)(v7), 64);
    }
    v8 = mk_i_narrow((uint64_t)mk_i_signed(v5, 64), 32);
    return v8;
}
static uint32_t mk_fn10(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint8_t v8;
    (void)&v8;
    uint8_t v9;
    (void)&v9;
    uint8_t v10;
    (void)&v10;
    v4 = ((uint64_t)(v0) > (uint64_t)(v1));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = ((uint64_t)(v2) > (uint64_t)(v3));
        v5 = v6;
    }
    if (v5) {
        v7 = 1;
    }
    else {
        v8 = ((uint64_t)(v1) < (uint64_t)(v2));
        v7 = v8;
    }
    if (v7) {
        v9 = 1;
    }
    else {
        v10 = ((uint64_t)(v3) < (uint64_t)(v0));
        v9 = v10;
    }
    if (v9) {
        return UINT64_C(0);
    }
    return UINT64_C(1);
}
static uint32_t mk_fn11(uint32_t v0, uint32_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    v3 = ((uint64_t)(v1) > (uint64_t)(v2));
    if (v3) {
        return UINT64_C(0);
    }
    v4 = ((uint64_t)(v0) < (uint64_t)(v1));
    if (v4) {
        v5 = mk_fn9(v0, v1);
        return v5;
    }
    v6 = mk_fn9(v2, v0);
    return v6;
}
static uint32_t mk_fn12(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    v4 = mk_fn6(v0, v2);
    v5 = mk_fn7(v1, v3);
    v6 = mk_fn9(v4, v5);
    return v6;
}
static uint32_t mk_fn13(uint32_t v0, uint32_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v4, v8;
    MK_UNUSED_LOCAL uint64_t v7, v9, v10;
    MK_UNUSED_LOCAL uint8_t v5, v6, v11;
    v4 = mk_fn11(v0, v1, v2);
    v5 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(4096)));
    if (v5) {
        v7 = mk_i_narrow((uint64_t)(v4), 64);
        v8 = mk_fn9(v1, v2);
        v9 = mk_i_narrow((uint64_t)(v8), 64);
        v10 = mk_i_narrow((uint64_t)(UINT64_C(4)) * (uint64_t)(v9), 64);
        v11 = ((uint64_t)(v7) > (uint64_t)(v10));
        v6 = v11;
    }
    else {
        v6 = 0;
    }
    if (v6) {
        return UINT64_C(1);
    }
    return UINT64_C(0);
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
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5model_lower(uint32_t v0, uint32_t v1) {
    return mk_fn6(v0, v1);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5model_upper(uint32_t v0, uint32_t v1) {
    return mk_fn7(v0, v1);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5model_gap(uint32_t v0, uint32_t v1) {
    return mk_fn8(v0, v1);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5model_span(uint32_t v0, uint32_t v1) {
    return mk_fn9(v0, v1);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5model_overlap(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3) {
    return mk_fn10(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5model_distance(uint32_t v0, uint32_t v1, uint32_t v2) {
    return mk_fn11(v0, v1, v2);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5model_merge_cost(uint32_t v0, uint32_t v1, uint32_t v2, uint32_t v3) {
    return mk_fn12(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_5model_outlier(uint32_t v0, uint32_t v1, uint32_t v2) {
    return mk_fn13(v0, v1, v2);
}
