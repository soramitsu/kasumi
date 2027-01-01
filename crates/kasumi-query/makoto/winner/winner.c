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
static uint8_t mk_fn6(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t *v4);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint8_t mk_fn6(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t *v4) {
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
    uint64_t v8;
    (void)&v8;
    uint8_t v9;
    (void)&v9;
    uint8_t v10;
    (void)&v10;
    v5 = !(((v1) == (v2)));
    if (v5) {
        v6 = 1;
    }
    else {
        v7 = ((uint64_t)(v0) >= (uint64_t)(v3));
        v6 = v7;
    }
    if (v6) {
        (*v4) = v0;
        return UINT64_C(0);
    }
    v8 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(UINT64_C(1)), 64);
    (*v4) = v8;
    v9 = (((*v4)) == (v3));
    if (v9) {
        v10 = UINT64_C(1);
    }
    else {
        v10 = UINT64_C(0);
    }
    return v10;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6winner_step(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t *v4) {
    return mk_fn6(v0, v1, v2, v3, v4);
}
