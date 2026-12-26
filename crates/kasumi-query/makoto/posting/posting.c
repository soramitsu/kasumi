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
static uint8_t mk_fn6(uint64_t v0, uint64_t v1);
static uint8_t mk_fn7(uint64_t v0, uint64_t v1);
static uint8_t mk_fn8(uint8_t v0);
static uint8_t mk_fn9(uint64_t v0, uint64_t v1);
static uint8_t mk_fn10(uint64_t v0, uint64_t v1);
static uint8_t mk_fn11(uint64_t v0, uint64_t v1);
static uint8_t mk_fn12(uint8_t v0);
static uint8_t mk_fn13(uint64_t v0);
static uint8_t mk_fn14(uint64_t v0, uint64_t v1);
static uint8_t mk_fn15(uint64_t v0, uint64_t v1);
static uint64_t mk_fn16(uint64_t v0, uint64_t v1);
static uint64_t mk_fn17(uint64_t v0);
static uint8_t mk_fn18(uint64_t v0, uint64_t v1);
static uint8_t mk_fn19(uint64_t v0);
static uint8_t mk_fn20(uint8_t v0, uint8_t v1);
static uint8_t mk_fn21(uint64_t v0);
static uint8_t mk_fn22(uint8_t v0);
static uint64_t mk_fn23(uint64_t v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn24(uint64_t v0, uint64_t v1, uint64_t v2);
static uint8_t mk_fn25(uint64_t v0, uint64_t v1);
static uint64_t mk_fn26(uint64_t v0, uint64_t v1);
static uint8_t mk_fn27(uint64_t v0, uint64_t v1);
static uint8_t mk_fn28(uint64_t v0);
static uint8_t mk_fn29(uint8_t v0);
static uint8_t mk_fn30(uint8_t v0, uint8_t v1);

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
static uint8_t mk_fn6(uint64_t v0, uint64_t v1) {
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
    v2 = ((uint64_t)(v0) >= (uint64_t)(UINT64_C(2)));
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
static uint8_t mk_fn7(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    v2 = !(((v0) == (v1)));
    if (v2) {
        v3 = UINT64_C(1);
    }
    else {
        v3 = UINT64_C(0);
    }
    return v3;
}
static uint8_t mk_fn8(uint8_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(4)));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static uint8_t mk_fn9(uint64_t v0, uint64_t v1) {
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
static uint8_t mk_fn10(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v2 = mk_i_udivrem(v1, UINT64_C(2), 0);
    v3 = ((uint64_t)(v0) > (uint64_t)(v2));
    if (v3) {
        v4 = UINT64_C(1);
    }
    else {
        v4 = UINT64_C(0);
    }
    return v4;
}
static uint8_t mk_fn11(uint64_t v0, uint64_t v1) {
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
    v2 = ((uint64_t)(v0) < (uint64_t)(v1));
    if (v2) {
        v4 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(UINT64_C(1)), 64);
        v5 = ((v4) == (v1));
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
static uint8_t mk_fn12(uint8_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = ((v0) == (UINT64_C(0)));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static uint8_t mk_fn13(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = !(((v0) == (UINT64_C(0))));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static uint8_t mk_fn14(uint64_t v0, uint64_t v1) {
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
static uint8_t mk_fn15(uint64_t v0, uint64_t v1) {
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
static uint64_t mk_fn16(uint64_t v0, uint64_t v1) {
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
static uint64_t mk_fn17(uint64_t v0) {
    (void)&v0;
    uint64_t v1;
    (void)&v1;
    v1 = mk_fn16(v0, UINT64_C(1));
    return v1;
}
static uint8_t mk_fn18(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    v2 = ((uint64_t)(v0) > (uint64_t)(v1));
    if (v2) {
        v3 = UINT64_C(1);
    }
    else {
        v3 = UINT64_C(0);
    }
    return v3;
}
static uint8_t mk_fn19(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(32)));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static uint8_t mk_fn20(uint8_t v0, uint8_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v2 = ((v0) == (UINT64_C(1)));
    if (v2) {
        return UINT64_C(1);
    }
    v3 = ((v1) == (UINT64_C(1)));
    if (v3) {
        v4 = UINT64_C(2);
    }
    else {
        v4 = UINT64_C(0);
    }
    return v4;
}
static uint8_t mk_fn21(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(8)));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static uint8_t mk_fn22(uint8_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = ((v0) == (UINT64_C(2)));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static uint64_t mk_fn23(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    v3 = ((uint64_t)(v1) > (uint64_t)(v0));
    if (v3) {
        return UINT64_C(0);
    }
    v4 = mk_i_narrow((uint64_t)(v0) - (uint64_t)(v1), 64);
    v5 = ((uint64_t)(v2) > (uint64_t)(v4));
    if (v5) {
        return UINT64_C(0);
    }
    v6 = mk_i_narrow((uint64_t)(v4) - (uint64_t)(v2), 64);
    return v6;
}
static uint64_t mk_fn24(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    v4 = mk_fn16(v0, v1);
    v5 = ((uint64_t)(v4) > (uint64_t)(v2));
    if (v5) {
        v6 = v2;
    }
    else {
        v6 = v4;
    }
    return v6;
}
static uint8_t mk_fn25(uint64_t v0, uint64_t v1) {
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
static uint64_t mk_fn26(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    v2 = ((uint64_t)(v1) > (uint64_t)(v0));
    if (v2) {
        return UINT64_C(0);
    }
    v3 = mk_i_narrow((uint64_t)(v0) - (uint64_t)(v1), 64);
    return v3;
}
static uint8_t mk_fn27(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v2 = mk_i_udivrem(v1, UINT64_C(2), 0);
    v3 = ((uint64_t)(v0) <= (uint64_t)(v2));
    if (v3) {
        v4 = UINT64_C(1);
    }
    else {
        v4 = UINT64_C(0);
    }
    return v4;
}
static uint8_t mk_fn28(uint64_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = ((v0) == (UINT64_C(0)));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static uint8_t mk_fn29(uint8_t v0) {
    (void)&v0;
    uint8_t v1;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    v1 = ((uint64_t)(v0) >= (uint64_t)(UINT64_C(2)));
    if (v1) {
        v2 = UINT64_C(1);
    }
    else {
        v2 = UINT64_C(0);
    }
    return v2;
}
static uint8_t mk_fn30(uint8_t v0, uint8_t v1) {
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
        v4 = !(((v1) == (UINT64_C(0))));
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
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_bounded(uint64_t v0, uint64_t v1) {
    return mk_fn6(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_repeated(uint64_t v0, uint64_t v1) {
    return mk_fn7(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_scalar(uint8_t v0) {
    return mk_fn8(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_covers(uint64_t v0, uint64_t v1) {
    return mk_fn9(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_too_many(uint64_t v0, uint64_t v1) {
    return mk_fn10(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_full(uint64_t v0, uint64_t v1) {
    return mk_fn11(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_resume(uint8_t v0) {
    return mk_fn12(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_nonempty(uint64_t v0) {
    return mk_fn13(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_smaller(uint64_t v0, uint64_t v1) {
    return mk_fn14(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_visit(uint64_t v0, uint64_t v1) {
    return mk_fn15(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_7posting_rows(uint64_t v0, uint64_t v1) {
    return mk_fn16(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_7posting_values(uint64_t v0) {
    return mk_fn17(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_over(uint64_t v0, uint64_t v1) {
    return mk_fn18(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_batch(uint64_t v0) {
    return mk_fn19(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_route(uint8_t v0, uint8_t v1) {
    return mk_fn20(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_edge(uint64_t v0) {
    return mk_fn21(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_present(uint8_t v0) {
    return mk_fn22(v0);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_7posting_net(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn23(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_7posting_estimate(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn24(v0, v1, v2);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_replace(uint64_t v0, uint64_t v1) {
    return mk_fn25(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_7posting_minus(uint64_t v0, uint64_t v1) {
    return mk_fn26(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_half(uint64_t v0, uint64_t v1) {
    return mk_fn27(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_empty(uint64_t v0) {
    return mk_fn28(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_by_value(uint8_t v0) {
    return mk_fn29(v0);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_7posting_incomplete(uint8_t v0, uint8_t v1) {
    return mk_fn30(v0, v1);
}
