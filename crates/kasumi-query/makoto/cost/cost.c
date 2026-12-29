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
static uint64_t mk_fn6(uint64_t v0);
static uint64_t mk_fn7(uint64_t v0, uint64_t v1);
static uint64_t mk_fn8(uint64_t v0, uint64_t v1);
static uint32_t mk_fn9(uint64_t v0, uint64_t v1, uint64_t *restrict v2);
static uint64_t mk_fn10(uint64_t v0, uint64_t v1);
static uint64_t mk_fn11(uint64_t v0, uint64_t v1, uint64_t v2);
static uint32_t mk_fn12(uint64_t v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn13(uint64_t v0, uint64_t v1, uint64_t v2);
static uint8_t mk_fn14(uint64_t v0, uint64_t v1, uint8_t v2, uint8_t v3, uint8_t v4);
static uint8_t mk_fn15(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4);
static uint64_t mk_fn16(uint64_t v0, uint64_t v1, uint64_t v2);
static uint8_t mk_fn17(uint64_t v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn18(uint64_t v0, uint64_t v1, uint64_t v2);
static uint8_t mk_fn19(uint64_t v0, uint64_t v1, uint64_t v2);
static uint8_t mk_fn20(uint64_t v0, uint64_t v1);
static uint8_t mk_fn21(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3);
static uint8_t mk_fn22(uint64_t v0);
static uint8_t mk_fn23(uint64_t v0, uint64_t v1, uint8_t v2, uint8_t v3);
static uint8_t mk_fn24(uint64_t v0, uint64_t v1, uint8_t v2);
static uint64_t mk_fn25(uint64_t v0, uint64_t v1, uint8_t v2);
static uint64_t mk_fn26(uint64_t v0, uint8_t v1);
static uint64_t mk_fn27(uint64_t v0, uint8_t v1, uint8_t v2, uint8_t v3, uint8_t *restrict v4);
static uint8_t mk_fn28(uint64_t v0, uint64_t v1, uint64_t v2, uint8_t v3);
static uint8_t mk_fn29(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3);
static uint8_t mk_fn30(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint8_t v4, uint64_t *restrict v5, uint64_t *restrict v6);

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
static uint64_t mk_fn6(uint64_t v0) {
    #if (defined(__GNUC__) || defined(__clang__)) && ULLONG_MAX == UINT64_MAX
    return v0 ? 64 - __builtin_clzll(v0) : 0;
    #else
    uint64_t count = 0;
    while (v0) { v0 >>= 1; ++count; }
    return count;
    #endif
}
static uint64_t mk_fn7(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    v2 = mk_i_narrow((uint64_t)(UINT64_C(18446744073709551615)) - (uint64_t)(v1), 64);
    v3 = ((uint64_t)(v0) > (uint64_t)(v2));
    if (v3) {
        return UINT64_C(18446744073709551615);
    }
    v4 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(v1), 64);
    return v4;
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
static uint32_t mk_fn9(uint64_t v0, uint64_t v1, uint64_t *restrict v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v6, v7, v8, v9, v10;
    MK_UNUSED_LOCAL uint8_t v11, v12, v13, v14;
    v3 = mk_fn6(v1);
    v4 = mk_fn8(v0, v3);
    v5 = v4;
    v6 = mk_fn6(v0);
    v7 = mk_fn8(v1, v6);
    v8 = v7;
    v9 = mk_fn7(v0, v1);
    v10 = v9;
    v11 = ((uint64_t)(v5) <= (uint64_t)(v8));
    if (v11) {
        v13 = ((uint64_t)(v5) <= (uint64_t)(v10));
        v12 = v13;
    }
    else {
        v12 = 0;
    }
    if (v12) {
        (*v2) = v5;
        return UINT64_C(0);
    }
    v14 = ((uint64_t)(v8) <= (uint64_t)(v10));
    if (v14) {
        (*v2) = v8;
        return UINT64_C(1);
    }
    (*v2) = v10;
    return UINT64_C(2);
}
static uint64_t mk_fn10(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    v2 = ((v0) == (UINT64_C(0)));
    if (v2) {
        return UINT64_C(0);
    }
    v3 = mk_fn6(v1);
    v4 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(32)), 64);
    v5 = mk_fn8(v0, v4);
    return v5;
}
static uint64_t mk_fn11(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    v3 = mk_fn7(v1, v2);
    v4 = mk_fn8(v3, UINT64_C(4));
    v5 = mk_fn7(v0, v4);
    return v5;
}
static uint32_t mk_fn12(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v16;
    MK_UNUSED_LOCAL uint64_t v8, v11, v14;
    MK_UNUSED_LOCAL uint8_t v3, v4, v5, v6, v7, v9, v10, v12, v13, v15;
    v3 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(3)));
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = ((uint64_t)(v0) > (uint64_t)(UINT64_C(256)));
        v4 = v5;
    }
    if (v4) {
        v6 = 1;
    }
    else {
        v7 = ((uint64_t)(v1) < (uint64_t)(UINT64_C(1024)));
        v6 = v7;
    }
    if (v6) {
        return UINT64_C(0);
    }
    v8 = mk_i_udivrem(v2, UINT64_C(8), 0);
    v9 = ((uint64_t)(v1) >= (uint64_t)(v8));
    if (v9) {
        v11 = mk_i_udivrem(v2, UINT64_C(8), 0);
        v12 = ((uint64_t)(v1) > (uint64_t)(v11));
        if (v12) {
            v13 = 1;
        }
        else {
            v14 = mk_i_udivrem(v2, UINT64_C(8), 1);
            v15 = ((v14) == (UINT64_C(0)));
            v13 = v15;
        }
        v10 = v13;
    }
    else {
        v10 = 0;
    }
    if (v10) {
        v16 = UINT64_C(1);
    }
    else {
        v16 = UINT64_C(0);
    }
    return v16;
}
static uint64_t mk_fn13(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v6, v7, v8, v10, v11;
    MK_UNUSED_LOCAL uint8_t v9;
    v3 = mk_fn6(v1);
    v4 = mk_fn8(v2, v3);
    v5 = v4;
    v6 = mk_fn8(v0, v1);
    v7 = mk_fn7(v2, v6);
    v8 = v7;
    v9 = ((uint64_t)(v5) < (uint64_t)(v8));
    if (v9) {
        v10 = v5;
    }
    else {
        v10 = v8;
    }
    v11 = mk_fn7(v0, v10);
    return v11;
}
static uint8_t mk_fn14(uint64_t v0, uint64_t v1, uint8_t v2, uint8_t v3, uint8_t v4) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint8_t v8;
    (void)&v8;
    uint64_t v9;
    (void)&v9;
    uint8_t v10;
    (void)&v10;
    v5 = ((v2) == (UINT64_C(1)));
    if (v5) {
        return UINT64_C(1);
    }
    v6 = ((v0) == (UINT64_C(0)));
    if (v6) {
        return UINT64_C(0);
    }
    v7 = ((v3) == (UINT64_C(1)));
    if (v7) {
        v8 = ((v4) == (UINT64_C(1)));
        if (v8) {
            return UINT64_C(2);
        }
        v9 = mk_i_udivrem(v1, UINT64_C(2), 0);
        v10 = ((uint64_t)(v0) <= (uint64_t)(v9));
        if (v10) {
            return UINT64_C(3);
        }
    }
    return UINT64_C(4);
}
static uint8_t mk_fn15(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint64_t v11, v12, v13;
    MK_UNUSED_LOCAL uint8_t v5, v6, v7, v8, v9, v10, v14, v15, v16, v17, v18;
    v5 = ((uint64_t)(v1) > (uint64_t)(UINT64_C(0)));
    if (v5) {
        v7 = ((uint64_t)(v1) >= (uint64_t)(v0));
        v6 = v7;
    }
    else {
        v6 = 0;
    }
    if (v6) {
        v8 = ((uint64_t)(v1) <= (uint64_t)(v3));
        if (v8) {
            v10 = ((uint64_t)(v1) < (uint64_t)(v4));
            v9 = v10;
        }
        else {
            v9 = 0;
        }
        if (v9) {
            return UINT64_C(2);
        }
        v11 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(v0), 64);
        v12 = mk_i_udivrem(v11, UINT64_C(2), 0);
        v13 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(v12), 64);
        v14 = ((uint64_t)(v13) <= (uint64_t)(v3));
        if (v14) {
            v16 = ((uint64_t)(v13) < (uint64_t)(v4));
            v15 = v16;
        }
        else {
            v15 = 0;
        }
        if (v15) {
            return UINT64_C(3);
        }
    }
    v17 = ((uint64_t)(v2) <= (uint64_t)(v3));
    if (v17) {
        v18 = UINT64_C(1);
    }
    else {
        v18 = UINT64_C(0);
    }
    return v18;
}
static uint64_t mk_fn16(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v7, v8, v10, v11;
    MK_UNUSED_LOCAL uint8_t v6, v9;
    v3 = mk_fn6(v1);
    v4 = mk_fn8(v0, v3);
    v5 = v4;
    v6 = ((uint64_t)(v1) < (uint64_t)(v2));
    if (v6) {
        v7 = v1;
    }
    else {
        v7 = v2;
    }
    v8 = v7;
    v9 = ((uint64_t)(v5) > (uint64_t)(v8));
    if (v9) {
        v10 = v5;
    }
    else {
        v10 = v8;
    }
    v11 = mk_fn7(v0, v10);
    return v11;
}
static uint8_t mk_fn17(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    v3 = ((uint64_t)(v0) > (uint64_t)(v2));
    if (v3) {
        return UINT64_C(0);
    }
    v4 = ((uint64_t)(v1) <= (uint64_t)(v2));
    if (v4) {
        v5 = UINT64_C(1);
    }
    else {
        v5 = UINT64_C(2);
    }
    return v5;
}
static uint64_t mk_fn18(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v10, v11, v12, v13, v14, v15, v16, v17, v18, v19;
    MK_UNUSED_LOCAL uint8_t v3, v4, v5, v6, v7, v8, v9;
    v3 = ((v0) == (UINT64_C(0)));
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = ((uint64_t)(v0) > (uint64_t)(UINT64_C(8)));
        v4 = v5;
    }
    if (v4) {
        v6 = 1;
    }
    else {
        v7 = ((uint64_t)(v1) > (uint64_t)(v2));
        v6 = v7;
    }
    if (v6) {
        v8 = 1;
    }
    else {
        v9 = ((uint64_t)(v0) > (uint64_t)(v2));
        v8 = v9;
    }
    if (v8) {
        return UINT64_C(0);
    }
    v10 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
    v11 = mk_i_udivrem(v10, v0, 0);
    v12 = mk_i_narrow((uint64_t)(UINT64_C(1)) + (uint64_t)(v11), 64);
    v13 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(UINT64_C(1)), 64);
    v14 = mk_fn6(v12);
    v15 = mk_i_narrow((uint64_t)(v13) * (uint64_t)(v14), 64);
    v16 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(UINT64_C(1)), 64);
    v17 = mk_i_udivrem(v16, UINT64_C(2), 0);
    v18 = mk_fn8(v1, v17);
    v19 = mk_fn7(v0, v18);
    return v19;
}
static uint8_t mk_fn19(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v7, v8, v9;
    MK_UNUSED_LOCAL uint8_t v3, v4, v5, v6, v10, v11;
    v3 = ((v1) == (UINT64_C(0)));
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = ((uint64_t)(v1) < (uint64_t)(v0));
        v4 = v5;
    }
    if (v4) {
        return UINT64_C(0);
    }
    v6 = ((uint64_t)(v1) <= (uint64_t)(v2));
    if (v6) {
        return UINT64_C(1);
    }
    v7 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(v0), 64);
    v8 = mk_i_udivrem(v7, UINT64_C(2), 0);
    v9 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(v8), 64);
    v10 = ((uint64_t)(v9) <= (uint64_t)(v2));
    if (v10) {
        v11 = UINT64_C(2);
    }
    else {
        v11 = UINT64_C(0);
    }
    return v11;
}
static uint8_t mk_fn20(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v2 = !(((v0) == (v1)));
    if (v2) {
        return UINT64_C(0);
    }
    v3 = ((uint64_t)(v0) <= (uint64_t)(UINT64_C(16)));
    if (v3) {
        v4 = UINT64_C(1);
    }
    else {
        v4 = UINT64_C(2);
    }
    return v4;
}
static uint8_t mk_fn21(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint8_t v4, v5, v6, v7, v8, v9, v10, v11;
    v4 = ((uint64_t)(v0) <= (uint64_t)(UINT64_C(7)));
    if (v4) {
        v5 = ((uint64_t)(v0) >= (uint64_t)(UINT64_C(4)));
        if (v5) {
            v7 = ((v1) == (v0));
            v6 = v7;
        }
        else {
            v6 = 0;
        }
        if (v6) {
            v9 = ((v2) == (v0));
            v8 = v9;
        }
        else {
            v8 = 0;
        }
        if (v8) {
            return UINT64_C(1);
        }
        return UINT64_C(0);
    }
    v10 = ((uint64_t)(v3) >= (uint64_t)(UINT64_C(64)));
    if (v10) {
        v11 = UINT64_C(2);
    }
    else {
        v11 = UINT64_C(3);
    }
    return v11;
}
static uint8_t mk_fn22(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v1 = ((uint64_t)(v0) >= (uint64_t)(UINT64_C(8)));
    if (v1) {
        v3 = ((uint64_t)(v0) <= (uint64_t)(UINT64_C(16)));
        v2 = v3;
    }
    else {
        v2 = 0;
    }
    if (v2) {
        v4 = UINT64_C(1);
    }
    else {
        v4 = UINT64_C(0);
    }
    return v4;
}
static uint8_t mk_fn23(uint64_t v0, uint64_t v1, uint8_t v2, uint8_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v6, v7, v8, v10, v11;
    MK_UNUSED_LOCAL uint8_t v4, v5, v9, v12, v13, v14, v15;
    v4 = ((uint64_t)(v0) > (uint64_t)(UINT64_C(64)));
    if (v4) {
        return UINT64_C(0);
    }
    v5 = ((v3) == (UINT64_C(1)));
    if (v5) {
        v7 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(UINT64_C(1)), 64);
        v6 = mk_i_udivrem(v7, UINT64_C(2), 0);
    }
    else {
        v6 = v0;
    }
    v8 = v6;
    v9 = ((uint64_t)(v8) < (uint64_t)(UINT64_C(8)));
    if (v9) {
        v10 = UINT64_C(8);
    }
    else {
        v10 = v8;
    }
    v11 = v10;
    v12 = ((v2) == (UINT64_C(1)));
    if (v12) {
        v14 = ((uint64_t)(v1) >= (uint64_t)(v11));
        v13 = v14;
    }
    else {
        v13 = 0;
    }
    if (v13) {
        v15 = UINT64_C(1);
    }
    else {
        v15 = UINT64_C(0);
    }
    return v15;
}
static uint8_t mk_fn24(uint64_t v0, uint64_t v1, uint8_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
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
    v3 = ((v2) == (UINT64_C(1)));
    if (v3) {
        v5 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(64)));
        v4 = v5;
    }
    else {
        v4 = 0;
    }
    if (v4) {
        v6 = 1;
    }
    else {
        v7 = ((uint64_t)(v1) > (uint64_t)(UINT64_C(1)));
        v6 = v7;
    }
    if (v6) {
        v8 = UINT64_C(1);
    }
    else {
        v8 = UINT64_C(0);
    }
    return v8;
}
static uint64_t mk_fn25(uint64_t v0, uint64_t v1, uint8_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    v3 = ((v2) == (UINT64_C(1)));
    if (v3) {
        v5 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(64)));
        v4 = v5;
    }
    else {
        v4 = 0;
    }
    if (v4) {
        return v1;
    }
    v6 = ((uint64_t)(v1) > (uint64_t)(UINT64_C(0)));
    if (v6) {
        v7 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(UINT64_C(1)), 64);
    }
    else {
        v7 = UINT64_C(0);
    }
    return v7;
}
static uint64_t mk_fn26(uint64_t v0, uint8_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    v2 = ((v1) == (UINT64_C(1)));
    if (v2) {
        v3 = mk_i_narrow((uint64_t)(UINT64_C(18446744073709551615)) - (uint64_t)(v0), 64);
    }
    else {
        v3 = v0;
    }
    return v3;
}
static uint64_t mk_fn27(uint64_t v0, uint8_t v1, uint8_t v2, uint8_t v3, uint8_t *restrict v4) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    v5 = ((v3) == (UINT64_C(1)));
    if (v5) {
        v6 = mk_i_narrow((uint64_t)(UINT64_C(255)) - (uint64_t)(v1), 8);
    }
    else {
        v6 = v1;
    }
    (*v4) = v6;
    v7 = mk_fn26(v0, v2);
    return v7;
}
static uint8_t mk_fn28(uint64_t v0, uint64_t v1, uint64_t v2, uint8_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint8_t v4, v5, v6, v7, v8, v9, v10, v11, v12, v13, v14;
    v4 = ((v3) == (UINT64_C(1)));
    if (v4) {
        v6 = ((uint64_t)(v0) <= (uint64_t)(v2));
        v5 = v6;
    }
    else {
        v5 = 0;
    }
    if (v5) {
        v7 = 1;
    }
    else {
        v8 = !(((v3) == (UINT64_C(1))));
        if (v8) {
            v10 = ((v2) == (UINT64_C(1)));
            v9 = v10;
        }
        else {
            v9 = 0;
        }
        v7 = v9;
    }
    if (v7) {
        return UINT64_C(2);
    }
    v11 = ((v3) == (UINT64_C(1)));
    if (v11) {
        v13 = ((uint64_t)(v1) <= (uint64_t)(v2));
        v12 = v13;
    }
    else {
        v12 = 0;
    }
    if (v12) {
        v14 = UINT64_C(1);
    }
    else {
        v14 = UINT64_C(0);
    }
    return v14;
}
static uint8_t mk_fn29(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3) {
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
    v4 = ((uint64_t)(v0) <= (uint64_t)(v1));
    if (v4) {
        v6 = ((uint64_t)(v3) < (uint64_t)(v2));
        v5 = v6;
    }
    else {
        v5 = 0;
    }
    if (v5) {
        v7 = UINT64_C(1);
    }
    else {
        v7 = UINT64_C(0);
    }
    return v7;
}
static uint8_t mk_fn30(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint8_t v4, uint64_t *restrict v5, uint64_t *restrict v6) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    MK_UNUSED_LOCAL uint64_t v8, v10, v11, v14;
    MK_UNUSED_LOCAL uint8_t v7, v9, v12, v13;
    (*v5) = UINT64_C(0);
    (*v6) = UINT64_C(0);
    v7 = ((v2) == (v3));
    if (v7) {
        return UINT64_C(1);
    }
    v8 = mk_i_udivrem(v0, UINT64_C(32), 0);
    v9 = ((uint64_t)(v8) < (uint64_t)(UINT64_C(64)));
    if (v9) {
        v10 = v8;
    }
    else {
        v10 = UINT64_C(64);
    }
    v11 = v10;
    v12 = ((uint64_t)(v11) < (uint64_t)(v1));
    if (v12) {
        return UINT64_C(0);
    }
    (*v5) = v11;
    v13 = ((v4) == (UINT64_C(1)));
    if (v13) {
        v14 = v3;
    }
    else {
        v14 = v2;
    }
    (*v6) = v14;
    return UINT64_C(2);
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
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_width(uint64_t v0) {
    return mk_fn6(v0);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_4cost_intersection(uint64_t v0, uint64_t v1, uint64_t *v2) {
    return mk_fn9(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_documents(uint64_t v0, uint64_t v1) {
    return mk_fn10(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_hash_steps(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn11(v0, v1, v2);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_4cost_packed(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn12(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_ordered(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn13(v0, v1, v2);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_route(uint64_t v0, uint64_t v1, uint8_t v2, uint8_t v3, uint8_t v4) {
    return mk_fn14(v0, v1, v2, v3, v4);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_alternative(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4) {
    return mk_fn15(v0, v1, v2, v3, v4);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_lower(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn16(v0, v1, v2);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_decision(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn17(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_classification(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn18(v0, v1, v2);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_allowance(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn19(v0, v1, v2);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_endpoint(uint64_t v0, uint64_t v1) {
    return mk_fn20(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_lookup(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    return mk_fn21(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_short_key(uint64_t v0) {
    return mk_fn22(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_bins(uint64_t v0, uint64_t v1, uint8_t v2, uint8_t v3) {
    return mk_fn23(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_record(uint64_t v0, uint64_t v1, uint8_t v2) {
    return mk_fn24(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_pending(uint64_t v0, uint64_t v1, uint8_t v2) {
    return mk_fn25(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_count_key(uint64_t v0, uint8_t v1) {
    return mk_fn26(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4cost_priority(uint64_t v0, uint8_t v1, uint8_t v2, uint8_t v3, uint8_t *v4) {
    return mk_fn27(v0, v1, v2, v3, v4);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_frontier(uint64_t v0, uint64_t v1, uint64_t v2, uint8_t v3) {
    return mk_fn28(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_rankable(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    return mk_fn29(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4cost_prefix(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint8_t v4, uint64_t *v5, uint64_t *v6) {
    return mk_fn30(v0, v1, v2, v3, v4, v5, v6);
}
