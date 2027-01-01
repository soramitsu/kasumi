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
typedef unsigned __int128 mk_u128;
_Static_assert(sizeof(mk_u128) == 16 && sizeof(__int128) == 16, "128-bit integer widths");


typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");

static mk_unit mk_fn5(void);
static mk_u128 mk_fn6(uint64_t v0);
static uint64_t mk_fn7(uint64_t v0, uint64_t *restrict v1);
static uint64_t mk_fn8(uint64_t v0, uint64_t v1);
static uint64_t mk_fn9(uint64_t v0, uint64_t v1);
static uint64_t mk_fn10(uint64_t v0, uint64_t v1);
static uint64_t mk_fn11(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t *restrict v5);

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
static inline mk_u128 mk_w_shr(mk_u128 x, uint64_t k, int is_signed) {
    k &= 127U;
    if (!is_signed) return x >> k;
    mk_u128 sign = (mk_u128)1 << 127;
    /* x ^ sign biases the value by 2^127, a multiple of 2^k (see mk_i_shr). */
    return ((x ^ sign) >> k) - (sign >> k);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static mk_u128 mk_fn6(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    mk_u128 v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    mk_u128 v4;
    (void)&v4;
    mk_u128 v5;
    (void)&v5;
    mk_u128 v6;
    (void)&v6;
    v1 = ((v0) == (UINT64_C(0)));
    if (v1) {
        return ((mk_u128)UINT64_C(0));
    }
    v2 = ((mk_u128)(uint64_t)(v0));
    v3 = mk_i_narrow((uint64_t)(v0) - (uint64_t)(UINT64_C(1)), 64);
    v4 = ((mk_u128)(uint64_t)(v3));
    v5 = (((mk_u128)(v2)) * ((mk_u128)(v4)));
    v6 = mk_w_shr(((mk_u128)(v5)), (uint64_t)(UINT64_C(1)), 0);
    return v6;
}
static uint64_t mk_fn7(uint64_t v0, uint64_t *restrict v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    mk_u128 v3;
    (void)&v3;
    mk_u128 v4;
    (void)&v4;
    mk_u128 v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    v2 = ((uint64_t)(v0) <= (uint64_t)(UINT64_C(1)));
    if (v2) {
        (*v1) = UINT64_C(0);
        return UINT64_C(0);
    }
    v3 = mk_fn6(v0);
    v4 = v3;
    v5 = mk_w_shr(((mk_u128)(v4)), (uint64_t)(UINT64_C(64)), 0);
    v6 = mk_i_narrow((uint64_t)((mk_u128)(v5)), 64);
    (*v1) = v6;
    v7 = mk_i_narrow((uint64_t)((mk_u128)(v4)), 64);
    return v7;
}
static uint64_t mk_fn8(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    mk_u128 v2;
    (void)&v2;
    mk_u128 v3;
    (void)&v3;
    mk_u128 v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    v2 = ((mk_u128)(uint64_t)(v0));
    v3 = ((mk_u128)(uint64_t)(v1));
    v4 = (((mk_u128)(v2)) * ((mk_u128)(v3)));
    v5 = (((mk_u128)(v4)) > ((mk_u128)(((mk_u128)UINT64_C(18446744073709551615)))));
    if (v5) {
        return UINT64_C(18446744073709551615);
    }
    v6 = mk_i_narrow((uint64_t)((mk_u128)(v4)), 64);
    return v6;
}
static uint64_t mk_fn9(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    v2 = ((uint64_t)(v0) > (uint64_t)(v1));
    if (v2) {
        v3 = mk_i_narrow((uint64_t)(v0) - (uint64_t)(v1), 64);
    }
    else {
        v3 = UINT64_C(0);
    }
    return v3;
}
static uint64_t mk_fn10(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    v2 = ((v1) == (UINT64_C(0)));
    if (v2) {
        v3 = 1;
    }
    else {
        v4 = ((v0) == (UINT64_C(18446744073709551615)));
        v3 = v4;
    }
    if (v3) {
        v5 = v0;
    }
    else {
        v5 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(UINT64_C(1)), 64);
    }
    return v5;
}
static uint64_t mk_fn11(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t *restrict v5) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL mk_u128 v16, v17, v18, v20, v21, v22, v23, v24, v25;
    MK_UNUSED_LOCAL uint64_t v6, v7, v8, v9, v10, v14, v15, v19, v27, v29;
    MK_UNUSED_LOCAL uint8_t v11, v12, v13, v26, v28;
    v6 = mk_fn9(v1, UINT64_C(1));
    v7 = mk_fn8(v6, v2);
    v8 = v7;
    v9 = mk_fn9(v0, v8);
    v10 = v9;
    v11 = !(((v10) == (v2)));
    if (v11) {
        v13 = !(((v1) == (UINT64_C(0))));
        v12 = v13;
    }
    else {
        v12 = 0;
    }
    if (v12) {
        v14 = mk_i_udivrem(v0, v1, 0);
        v15 = mk_i_udivrem(v0, v1, 1);
        v16 = ((mk_u128)(uint64_t)(v1));
        v17 = mk_fn6(v14);
        v18 = (((mk_u128)(v16)) * ((mk_u128)(v17)));
        v19 = mk_i_narrow((uint64_t)(v15) * (uint64_t)(v14), 64);
        v20 = ((mk_u128)(uint64_t)(v19));
        v21 = (((mk_u128)(v18)) + ((mk_u128)(v20)));
        v22 = ((mk_u128)(uint64_t)(v3));
        v23 = (((mk_u128)(v22)) << ((uint64_t)(UINT64_C(64)) & 127U));
        v24 = ((mk_u128)(uint64_t)(v4));
        v25 = (((mk_u128)(v23)) | ((mk_u128)(v24)));
        v26 = ((v25) == (v21));
        if (v26) {
            v27 = mk_fn10(v14, v15);
            (*v5) = v27;
            return v14;
        }
    }
    (*v5) = v2;
    v28 = ((v10) == (UINT64_C(0)));
    if (v28) {
        v29 = UINT64_C(1);
    }
    else {
        v29 = v10;
    }
    return v29;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
    (void)&mk_fn9;
    (void)&mk_fn10;
    (void)&mk_fn11;
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6bounds_pairs(uint64_t v0, uint64_t *v1) {
    return mk_fn7(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6bounds_whole(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t *v5) {
    return mk_fn11(v0, v1, v2, v3, v4, v5);
}
