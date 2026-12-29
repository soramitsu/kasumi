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
static uint8_t mk_fn6(uint64_t v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn7(uint64_t v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn8(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3);
static uint64_t mk_fn9(uint64_t v0, uint64_t v1);
static uint8_t mk_fn10(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t *v3);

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
static uint8_t mk_fn6(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    v3 = ((uint64_t)(v0) >= (uint64_t)(UINT64_C(2)));
    if (v3) {
        v5 = mk_i_udivrem(v2, UINT64_C(2), 0);
        v6 = ((uint64_t)(v1) <= (uint64_t)(v5));
        v4 = v6;
    }
    else {
        v4 = 0;
    }
    if (v4) {
        v7 = UINT64_C(1);
    }
    else {
        v7 = UINT64_C(0);
    }
    return v7;
}
static uint64_t mk_fn7(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint64_t v8;
    (void)&v8;
    v3 = ((v1) == (UINT64_C(0)));
    if (v3) {
        return UINT64_C(0);
    }
    v4 = ((uint64_t)(v0) < (uint64_t)(v1));
    if (v4) {
        v5 = v0;
    }
    else {
        v5 = mk_i_narrow((uint64_t)(v1) - (uint64_t)(UINT64_C(1)), 64);
    }
    v6 = v5;
    v7 = ((uint64_t)(v6) > (uint64_t)(v2));
    if (v7) {
        v8 = mk_i_narrow((uint64_t)(v6) - (uint64_t)(v2), 64);
    }
    else {
        v8 = UINT64_C(0);
    }
    return v8;
}
static uint64_t mk_fn8(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v11, v12, v13;
    MK_UNUSED_LOCAL uint8_t v4, v5, v6, v7, v8, v9, v10;
    v4 = ((v2) == (UINT64_C(0)));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = ((uint64_t)(v2) > (uint64_t)(UINT64_C(8)));
        v5 = v6;
    }
    if (v5) {
        v7 = 1;
    }
    else {
        v8 = ((v3) == (UINT64_C(0)));
        v7 = v8;
    }
    if (v7) {
        v9 = 1;
    }
    else {
        v10 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(8)));
        v9 = v10;
    }
    if (v9) {
        return UINT64_C(0);
    }
    v11 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
    v12 = mk_i_narrow((uint64_t)(v11) * (uint64_t)(v3), 64);
    v13 = mk_fn7(v0, v1, v12);
    return v13;
}
static uint64_t mk_fn9(uint64_t v0, uint64_t v1) {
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
static uint8_t mk_fn10(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t *v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    v4 = mk_fn9(v0, v1);
    (*v3) = v4;
    v5 = ((uint64_t)((*v3)) > (uint64_t)(v2));
    if (v5) {
        v6 = UINT64_C(1);
    }
    else {
        v6 = UINT64_C(0);
    }
    return v6;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
    (void)&mk_fn9;
    (void)&mk_fn10;
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6cutoff_eligible(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn6(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6cutoff_budget(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    return mk_fn8(v0, v1, v2, v3);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6cutoff_step(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t *v3) {
    return mk_fn10(v0, v1, v2, v3);
}
