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
static uint8_t mk_fn6(uint64_t v0);
static uint64_t mk_fn7(uint64_t v0);
static uint64_t mk_fn8(uint64_t v0, uint64_t v1);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint8_t mk_fn6(uint64_t v0) {
    (void)&v0;
    uint64_t v1;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    v1 = mk_i_narrow((uint64_t)(v0) - (uint64_t)(UINT64_C(1)), 64);
    v2 = mk_i_narrow((uint64_t)(v0) & (uint64_t)(v1), 64);
    v3 = ((v2) == (UINT64_C(0)));
    if (v3) {
        v5 = !(((v0) == (UINT64_C(0))));
        v4 = v5;
    }
    else {
        v4 = 0;
    }
    if (v4) {
        v6 = UINT64_C(1);
    }
    else {
        v6 = UINT64_C(0);
    }
    return v6;
}
static uint64_t mk_fn7(uint64_t v0) {
    (void)&v0;
    uint64_t v1;
    (void)&v1;
    v1 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(UINT64_C(1)), 64);
    return v1;
}
static uint64_t mk_fn8(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    v2 = !(((v1) == (UINT64_C(1))));
    if (v2) {
        return UINT64_C(1);
    }
    v3 = ((v0) == (UINT64_C(18446744073709551615)));
    if (v3) {
        v4 = v0;
    }
    else {
        v4 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(UINT64_C(1)), 64);
    }
    return v4;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_8schedule_probe(uint64_t v0) {
    return mk_fn6(v0);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_8schedule_seed(uint64_t v0) {
    return mk_fn7(v0);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_8schedule_advance(uint64_t v0, uint64_t v1) {
    return mk_fn8(v0, v1);
}
