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
static uint32_t mk_fn6(uint64_t v0);
static uint64_t mk_fn7(uint64_t v0);
static uint64_t mk_fn8(uint32_t v0, uint32_t v1, uint64_t v2);
static uint64_t mk_fn9(uint64_t v0, uint64_t v1, uint64_t v2, uint32_t *v3, uint64_t *v4);
static uint64_t mk_fn10(uint64_t v0, uint64_t v1, uint32_t v2);
static uint64_t mk_fn11(uint64_t v0);
static uint64_t mk_fn12(uint64_t v0, uint64_t v1);
static uint8_t mk_fn13(uint64_t v0, uint64_t v1);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}

static inline uint64_t mk_i_shr(uint64_t x, uint64_t k, unsigned width, int is_signed) {
    k &= (width - 1U) & 63U;
    if (!is_signed) return x >> k;
    uint64_t mask = mk_i_mask(width);
    uint64_t sign = (mask >> 1) + 1;
    // x ^ sign biases the signed value by 2^(width-1), a multiple of 2^k.
    // Subtracting the shifted bias recovers the floor quotient, modulo the word width.
    return (((x ^ sign) >> k) - (sign >> k)) & mask;
}

static inline uint64_t mk_i_udivrem(uint64_t a, uint64_t b, int remainder) {
    if (b == 0) return 0;
    return remainder ? a % b : a / b;
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint32_t mk_fn6(uint64_t v0) {
    (void)&v0;
    MK_UNUSED_LOCAL uint32_t v10;
    MK_UNUSED_LOCAL uint64_t v1, v2, v3, v4, v5, v6, v7, v8, v9;
    v1 = mk_i_narrow((uint64_t)(v0) & (uint64_t)(UINT64_C(1085102592571150095)), 64);
    v2 = mk_i_shr(v1, UINT64_C(4), 64, 0);
    v3 = mk_i_narrow((uint64_t)(v1) | (uint64_t)(v2), 64);
    v4 = mk_i_narrow((uint64_t)(v3) & (uint64_t)(UINT64_C(71777214294589695)), 64);
    v5 = mk_i_shr(v4, UINT64_C(8), 64, 0);
    v6 = mk_i_narrow((uint64_t)(v4) | (uint64_t)(v5), 64);
    v7 = mk_i_narrow((uint64_t)(v6) & (uint64_t)(UINT64_C(281470681808895)), 64);
    v8 = mk_i_shr(v7, UINT64_C(16), 64, 0);
    v9 = mk_i_narrow((uint64_t)(v7) | (uint64_t)(v8), 64);
    v10 = mk_i_narrow((uint64_t)(v9), 32);
    return v10;
}
static uint64_t mk_fn7(uint64_t v0) {
    (void)&v0;
    uint64_t v1;
    (void)&v1;
    v1 = mk_i_narrow((uint64_t)(v0) & (uint64_t)(UINT64_C(17361641481138401520)), 64);
    return v1;
}
static uint64_t mk_fn8(uint32_t v0, uint32_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v4;
    MK_UNUSED_LOCAL uint64_t v5, v6, v7, v11;
    MK_UNUSED_LOCAL uint8_t v3, v8, v9, v10;
    v3 = ((uint64_t)(v1) < (uint64_t)(v0));
    if (v3) {
        return UINT64_C(0);
    }
    v4 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(v0), 32);
    v5 = mk_i_narrow((uint64_t)(v4), 64);
    v6 = mk_i_udivrem(v5, UINT64_C(64), 0);
    v7 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);
    v8 = ((uint64_t)(v7) > (uint64_t)(v2));
    if (v8) {
        v9 = 1;
    }
    else {
        v10 = ((uint64_t)(v7) > (uint64_t)(UINT64_C(131072)));
        v9 = v10;
    }
    if (v9) {
        v11 = UINT64_C(0);
    }
    else {
        v11 = v7;
    }
    return v11;
}
static uint64_t mk_fn9(uint64_t v0, uint64_t v1, uint64_t v2, uint32_t *v3, uint64_t *v4) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    uint64_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    uint8_t v8;
    (void)&v8;
    uint32_t v10;
    (void)&v10;
    uint32_t v11;
    (void)&v11;
    uint64_t v13;
    (void)&v13;
    uint8_t v14;
    (void)&v14;
    v6 = mk_fn7(v0);
    v7 = mk_fn7(v1);
    v8 = !(((v6) == (v7)));
    if (v8) {
        return UINT64_C(0);
    }
    v10 = mk_fn6(v0);
    v11 = mk_fn6(v1);
    v13 = mk_fn8(v10, v11, v2);
    v14 = !(((v13) == (UINT64_C(0))));
    if (v14) {
        (*v3) = v10;
        (*v4) = v6;
    }
    return v13;
}
static uint64_t mk_fn10(uint64_t v0, uint64_t v1, uint32_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint32_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    v3 = mk_fn7(v0);
    v4 = !(((v3) == (v1)));
    if (v4) {
        return UINT64_C(18446744073709551615);
    }
    v5 = mk_fn6(v0);
    v6 = (uint32_t)((0U + (uint32_t)(v5)) - (uint32_t)(v2));
    v7 = mk_i_narrow((uint64_t)(v6), 64);
    return v7;
}
static uint64_t mk_fn11(uint64_t v0) {
    (void)&v0;
    uint64_t v1;
    (void)&v1;
    uint32_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    v1 = mk_i_udivrem(v0, UINT64_C(64), 1);
    v2 = mk_i_narrow((uint64_t)(v1), 32);
    v3 = mk_i_narrow((uint64_t)(UINT64_C(1)) << ((uint64_t)(v2) & 63U), 64);
    return v3;
}
static uint64_t mk_fn12(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    v2 = mk_fn11(v1);
    v3 = mk_i_narrow((uint64_t)(v0) | (uint64_t)(v2), 64);
    return v3;
}
static uint8_t mk_fn13(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    v2 = mk_fn11(v1);
    v3 = mk_i_narrow((uint64_t)(v0) & (uint64_t)(v2), 64);
    v4 = !(((v3) == (UINT64_C(0))));
    if (v4) {
        v5 = UINT64_C(1);
    }
    else {
        v5 = UINT64_C(0);
    }
    return v5;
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
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_6packed_compact(uint64_t v0) {
    return mk_fn6(v0);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6packed_high(uint64_t v0) {
    return mk_fn7(v0);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6packed_words(uint32_t v0, uint32_t v1, uint64_t v2) {
    return mk_fn8(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6packed_layout(uint64_t v0, uint64_t v1, uint64_t v2, uint32_t *v3, uint64_t *v4) {
    return mk_fn9(v0, v1, v2, v3, v4);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6packed_offset(uint64_t v0, uint64_t v1, uint32_t v2) {
    return mk_fn10(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6packed_mask(uint64_t v0) {
    return mk_fn11(v0);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6packed_mark(uint64_t v0, uint64_t v1) {
    return mk_fn12(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6packed_member(uint64_t v0, uint64_t v1) {
    return mk_fn13(v0, v1);
}
