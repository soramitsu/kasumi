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
static uint64_t mk_fn6(uint32_t v0, uint32_t v1);
static uint8_t mk_fn7(uint64_t v0, uint64_t v1);
static uint8_t mk_fn8(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint64_t mk_fn6(uint32_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    v2 = mk_i_narrow((uint64_t)(v0), 64);
    v3 = mk_i_narrow((uint64_t)(v2) << ((uint64_t)(UINT64_C(32)) & 63U), 64);
    v4 = mk_i_narrow((uint64_t)(v1), 64);
    v5 = mk_i_narrow((uint64_t)(v3) | (uint64_t)(v4), 64);
    return v5;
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
    v2 = ((uint64_t)(v0) < (uint64_t)(v1));
    if (v2) {
        v3 = UINT64_C(0);
    }
    else {
        v4 = ((v0) == (v1));
        if (v4) {
            v5 = UINT64_C(1);
        }
        else {
            v5 = UINT64_C(2);
        }
        v3 = v5;
    }
    return v3;
}
static uint8_t mk_fn8(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    v4 = ((v0) == (v2));
    if (v4) {
        v5 = mk_fn7(v1, v3);
    }
    else {
        v5 = mk_fn7(v0, v2);
    }
    return v5;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_5words_join(uint32_t v0, uint32_t v1) {
    return mk_fn6(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5words_word(uint64_t v0, uint64_t v1) {
    return mk_fn7(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5words_pair(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3) {
    return mk_fn8(v0, v1, v2, v3);
}
