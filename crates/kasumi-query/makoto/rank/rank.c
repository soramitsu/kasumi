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
typedef struct { uint8_t *data; uint64_t len; } mk_slice_uint8_t;
_Static_assert(offsetof(mk_slice_uint8_t, data) == 0 && offsetof(mk_slice_uint8_t, len) == 8 && sizeof(mk_slice_uint8_t) == 16, "mk_slice_uint8_t layout");

static mk_unit mk_fn5(void);
static uint8_t mk_fn6(uint32_t v0, uint32_t v1);
static inline __attribute__((always_inline)) uint8_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint8_t mk_fn6(uint32_t v0, uint32_t v1) {
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint32_t v3, v4, v6, v7;
    MK_UNUSED_LOCAL uint8_t v2, v5, v8, v9, v10, v11;
    v2 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(2147483648)));
    if (v2) {
        v3 = mk_i_narrow((uint64_t)(UINT64_C(2147483647)) - (uint64_t)(v0), 32);
    }
    else {
        v3 = v0;
    }
    v4 = v3;
    v5 = ((uint64_t)(v1) < (uint64_t)(UINT64_C(2147483648)));
    if (v5) {
        v6 = mk_i_narrow((uint64_t)(UINT64_C(2147483647)) - (uint64_t)(v1), 32);
    }
    else {
        v6 = v1;
    }
    v7 = v6;
    v8 = ((uint64_t)(v4) < (uint64_t)(v7));
    if (v8) {
        v9 = UINT64_C(0);
    }
    else {
        v10 = ((v4) == (v7));
        if (v10) {
            v11 = UINT64_C(1);
        }
        else {
            v11 = UINT64_C(2);
        }
        v9 = v11;
    }
    return v9;
}
static inline __attribute__((always_inline)) uint8_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    uint64_t na = v0->len, nb = v1->len;
    size_t n = na < nb ? na : nb;
    const uint8_t *a = v0->data, *b = v1->data;
    int order = 0;
    if (n > 16) {
        order = memcmp(a, b, n);
    }
    else if (n >= 8) {
        order = memcmp(a, b, 8);
        if (!order) order = memcmp(a + (n - 8), b + (n - 8), 8);
    }
    else if (n >= 4) {
        order = memcmp(a, b, 4);
        if (!order) order = memcmp(a + (n - 4), b + (n - 4), 4);
    }
    else if (n >= 2) {
        order = memcmp(a, b, 2);
        if (!order) order = (int)a[n - 1] - (int)b[n - 1];
    }
    else if (n) order = (int)a[0] - (int)b[0];
    int sign = order ? (order > 0) - (order < 0) : (na > nb) - (na < nb);
    return (uint8_t)(1 + sign);
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4rank_score(uint32_t v0, uint32_t v1) {
    return mk_fn6(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4rank_id(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1) {
    return mk_fn7((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1);
}
