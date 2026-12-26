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
static uint8_t mk_fn6(uint8_t v0, uint8_t v1);
static uint8_t mk_fn7(uint8_t v0, uint8_t v1);




static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint8_t mk_fn6(uint8_t v0, uint8_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v2 = !(((v0) == (UINT64_C(2))));
    if (v2) {
        return UINT64_C(0);
    }
    v3 = ((v1) == (UINT64_C(1)));
    if (v3) {
        v4 = UINT64_C(2);
    }
    else {
        v4 = UINT64_C(1);
    }
    return v4;
}
static uint8_t mk_fn7(uint8_t v0, uint8_t v1) {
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
    uint8_t v6;
    (void)&v6;
    v2 = ((v0) == (UINT64_C(2)));
    if (v2) {
        return UINT64_C(0);
    }
    v3 = ((v0) == (UINT64_C(1)));
    if (v3) {
        v5 = ((v1) == (UINT64_C(1)));
        v4 = v5;
    }
    else {
        v4 = 0;
    }
    if (v4) {
        v6 = UINT64_C(2);
    }
    else {
        v6 = UINT64_C(1);
    }
    return v6;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_9direction_lead(uint8_t v0, uint8_t v1) {
    return mk_fn6(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_9direction_tie(uint8_t v0, uint8_t v1) {
    return mk_fn7(v0, v1);
}
