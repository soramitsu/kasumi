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



typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");

static mk_unit mk_fn5(void);
static uint64_t mk_fn6(uint64_t v0);
static uint8_t mk_fn7(uint64_t v0, uint64_t v1);
static uint8_t mk_fn8(uint64_t v0, uint64_t v1);
static uint8_t mk_fn9(uint64_t v0, uint64_t v1);
static uint8_t mk_fn10(uint64_t v0, uint64_t v1);
static uint64_t mk_fn11(uint64_t v0);
static uint8_t mk_fn12(uint64_t v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn13(uint64_t v0, uint64_t v1);
static uint64_t mk_fn14(uint64_t v0, uint64_t v1);
static uint8_t mk_fn15(uint8_t v0, uint8_t v1);
static uint8_t mk_fn16(uint8_t v0, uint8_t v1);
static uint8_t mk_fn17(uint8_t v0, uint64_t v1, uint64_t v2, uint8_t v3, uint64_t v4, uint64_t v5);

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
    (void)&v0;
    uint64_t v1;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    v1 = mk_i_udivrem(v0, UINT64_C(8), 0);
    v2 = mk_i_udivrem(v0, UINT64_C(8), 1);
    v3 = ((v2) == (UINT64_C(0)));
    if (v3) {
        v4 = v1;
    }
    else {
        v4 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    }
    return v4;
}
static uint8_t mk_fn7(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    v2 = ((uint64_t)(v0) >= (uint64_t)(UINT64_C(2)));
    if (v2) {
        v4 = ((uint64_t)(v0) < (uint64_t)(v1));
        v3 = v4;
    }
    else {
        v3 = 0;
    }
    if (v3) {
        v5 = UINT64_C(1);
    }
    else {
        v5 = UINT64_C(0);
    }
    return v5;
}
static uint8_t mk_fn8(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    v2 = ((uint64_t)(v0) < (uint64_t)(v1));
    if (v2) {
        v3 = UINT64_C(1);
    }
    else {
        v3 = UINT64_C(0);
    }
    return v3;
}
static uint8_t mk_fn9(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    v2 = !(((v0) == (UINT64_C(0))));
    if (v2) {
        v4 = mk_i_udivrem(v1, UINT64_C(2), 0);
        v5 = ((uint64_t)(v0) <= (uint64_t)(v4));
        v3 = v5;
    }
    else {
        v3 = 0;
    }
    if (v3) {
        v6 = UINT64_C(1);
    }
    else {
        v6 = UINT64_C(0);
    }
    return v6;
}
static uint8_t mk_fn10(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    v2 = mk_fn6(v1);
    v3 = mk_fn8(v0, v2);
    return v3;
}
static uint64_t mk_fn11(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    v1 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(4096)));
    if (v1) {
        v2 = v0;
    }
    else {
        v2 = UINT64_C(4096);
    }
    return v2;
}
static uint8_t mk_fn12(uint64_t v0, uint64_t v1, uint64_t v2) {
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
    v3 = ((uint64_t)(v0) > (uint64_t)(v2));
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = ((uint64_t)(v1) >= (uint64_t)(v2));
        v4 = v5;
    }
    if (v4) {
        v6 = UINT64_C(1);
    }
    else {
        v6 = UINT64_C(0);
    }
    return v6;
}
static uint64_t mk_fn13(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint64_t v3;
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
static uint64_t mk_fn14(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint64_t v3;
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
static uint8_t mk_fn15(uint8_t v0, uint8_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v2 = !(((v0) == (UINT64_C(0))));
    if (v2) {
        return UINT64_C(0);
    }
    v3 = !(((v1) == (UINT64_C(0))));
    if (v3) {
        v4 = UINT64_C(1);
    }
    else {
        v4 = UINT64_C(2);
    }
    return v4;
}
static uint8_t mk_fn16(uint8_t v0, uint8_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    v2 = ((v0) == (v1));
    if (v2) {
        v3 = UINT64_C(1);
    }
    else {
        v3 = UINT64_C(0);
    }
    return v3;
}
static uint8_t mk_fn17(uint8_t v0, uint64_t v1, uint64_t v2, uint8_t v3, uint64_t v4, uint64_t v5) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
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
    uint8_t v11;
    (void)&v11;
    uint8_t v12;
    (void)&v12;
    v6 = ((uint64_t)(v0) < (uint64_t)(v3));
    if (v6) {
        return UINT64_C(0);
    }
    v7 = ((uint64_t)(v0) > (uint64_t)(v3));
    if (v7) {
        return UINT64_C(2);
    }
    v8 = ((uint64_t)(v1) < (uint64_t)(v4));
    if (v8) {
        return UINT64_C(0);
    }
    v9 = ((uint64_t)(v1) > (uint64_t)(v4));
    if (v9) {
        return UINT64_C(2);
    }
    v10 = ((uint64_t)(v2) < (uint64_t)(v5));
    if (v10) {
        return UINT64_C(0);
    }
    v11 = ((uint64_t)(v2) > (uint64_t)(v5));
    if (v11) {
        v12 = UINT64_C(2);
    }
    else {
        v12 = UINT64_C(1);
    }
    return v12;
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
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6sparse_cutoff(uint64_t v0) {
    return mk_fn6(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6sparse_single(uint64_t v0, uint64_t v1) {
    return mk_fn7(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6sparse_below(uint64_t v0, uint64_t v1) {
    return mk_fn8(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6sparse_multiple(uint64_t v0, uint64_t v1) {
    return mk_fn9(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6sparse_narrow(uint64_t v0, uint64_t v1) {
    return mk_fn10(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6sparse_limit(uint64_t v0) {
    return mk_fn11(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6sparse_stop(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn12(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6sparse_broad(uint64_t v0, uint64_t v1) {
    return mk_fn13(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_6sparse_minimum(uint64_t v0, uint64_t v1) {
    return mk_fn14(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6sparse_existence(uint8_t v0, uint8_t v1) {
    return mk_fn15(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6sparse_scheduled(uint8_t v0, uint8_t v1) {
    return mk_fn16(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6sparse_priority(uint8_t v0, uint64_t v1, uint64_t v2, uint8_t v3, uint64_t v4, uint64_t v5) {
    return mk_fn17(v0, v1, v2, v3, v4, v5);
}
