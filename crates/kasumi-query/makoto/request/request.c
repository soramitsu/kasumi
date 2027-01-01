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
static uint8_t mk_fn6(uint8_t v0, uint64_t v1);
static uint8_t mk_fn7(uint64_t v0, uint64_t v1);
static uint8_t mk_fn8(uint64_t v0, uint64_t v1);
static uint8_t mk_fn9(uint64_t v0, uint64_t v1, uint8_t v2);
static uint8_t mk_fn10(uint64_t v0);

static inline uint64_t mk_i_udivrem(uint64_t a, uint64_t b, int remainder) {
    if (b == 0) return 0;
    return remainder ? a % b : a / b;
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint8_t mk_fn6(uint8_t v0, uint64_t v1) {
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
    v2 = ((v0) == (UINT64_C(0)));
    if (v2) {
        v3 = 1;
    }
    else {
        v4 = ((v1) == (UINT64_C(3420028085488415535)));
        v3 = v4;
    }
    if (v3) {
        v5 = UINT64_C(1);
    }
    else {
        v5 = UINT64_C(0);
    }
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
    v2 = ((v0) == (UINT64_C(0)));
    if (v2) {
        v3 = 1;
    }
    else {
        v4 = ((v0) == (v1));
        v3 = v4;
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
    v2 = ((uint64_t)(v0) <= (uint64_t)(v1));
    if (v2) {
        v3 = UINT64_C(1);
    }
    else {
        v3 = UINT64_C(0);
    }
    return v3;
}
static uint8_t mk_fn9(uint64_t v0, uint64_t v1, uint8_t v2) {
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
    v3 = ((v2) == (UINT64_C(1)));
    if (v3) {
        v5 = mk_i_udivrem(v1, UINT64_C(2), 0);
        v6 = ((uint64_t)(v0) <= (uint64_t)(v5));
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
static uint8_t mk_fn10(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = ((uint64_t)(v0) <= (uint64_t)(UINT64_C(1024)));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
    (void)&mk_fn9;
    (void)&mk_fn10;
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7request_ranks(uint8_t v0, uint64_t v1) {
    return mk_fn6(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7request_complete(uint64_t v0, uint64_t v1) {
    return mk_fn7(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7request_within(uint64_t v0, uint64_t v1) {
    return mk_fn8(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7request_selective(uint64_t v0, uint64_t v1, uint8_t v2) {
    return mk_fn9(v0, v1, v2);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7request_small_page(uint64_t v0) {
    return mk_fn10(v0);
}
