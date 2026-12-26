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
static uint8_t mk_fn6(uint64_t v0);
static uint8_t mk_fn7(uint64_t v0, uint8_t v1, uint64_t v2);




static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint8_t mk_fn6(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v1 = ((uint64_t)(v0) >= (uint64_t)(UINT64_C(2)));
    if (v1) {
        v3 = ((uint64_t)(v0) <= (uint64_t)(UINT64_C(8)));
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
static uint8_t mk_fn7(uint64_t v0, uint8_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint8_t v3, v4, v5, v6, v7, v8, v9, v10;
    v3 = ((uint64_t)(v0) >= (uint64_t)(UINT64_C(1)));
    if (v3) {
        v5 = ((uint64_t)(v0) <= (uint64_t)(UINT64_C(8)));
        v4 = v5;
    }
    else {
        v4 = 0;
    }
    if (v4) {
        v7 = ((v1) == (UINT64_C(0)));
        v6 = v7;
    }
    else {
        v6 = 0;
    }
    if (v6) {
        v9 = !(((v2) == (UINT64_C(0))));
        v8 = v9;
    }
    else {
        v8 = 0;
    }
    if (v8) {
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
    (void)&mk_fn7;
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6intake_operands(uint64_t v0) {
    return mk_fn6(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_6intake_dictionary(uint64_t v0, uint8_t v1, uint64_t v2) {
    return mk_fn7(v0, v1, v2);
}
