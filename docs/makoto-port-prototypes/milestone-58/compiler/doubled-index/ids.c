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
typedef struct { uint64_t *data; uint64_t len; } mk_slice_uint64_t;
_Static_assert(offsetof(mk_slice_uint64_t, data) == 0 && offsetof(mk_slice_uint64_t, len) == 8 && sizeof(mk_slice_uint64_t) == 16, "mk_slice_uint64_t layout");

static mk_unit mk_fn5(void);
static uint64_t mk_fn6(mk_slice_uint64_t *v0, uint64_t v1);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint64_t mk_fn6(mk_slice_uint64_t *v0, uint64_t v1) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v4, v5, v6, v8, v9, v10, v12, v13, v14, v15, v16;
    MK_UNUSED_LOCAL uint8_t v2, v3, v7, v11;
    v2 = ((uint64_t)(v1) > (uint64_t)(UINT64_C(65536)));
    if (v2) {
        v3 = 1;
    }
    else {
        v4 = (*v0).len;
        v5 = mk_i_narrow((uint64_t)(v4), 64);
        v6 = mk_i_narrow((uint64_t)(UINT64_C(2)) * (uint64_t)(v1), 64);
        v7 = !(((v5) == (v6)));
        v3 = v7;
    }
    if (v3) {
        return UINT64_C(0);
    }
    v8 = mk_i_narrow((uint64_t)(v1), 64);
    v9 = UINT64_C(0);
    v10 = UINT64_C(0);
    for (;;) {
        v11 = ((uint64_t)(v9) < (uint64_t)(v8));
        if (!(v11)) break;
        v12 = mk_i_narrow((uint64_t)(UINT64_C(2)) * (uint64_t)(v9), 64);
        v13 = ((v12) < (*v0).len ? (v12) : (v12) % ((*v0).len + ((*v0).len == 0)));
        v14 = (*v0).data[v13];
        v15 = mk_i_narrow((uint64_t)(v10) ^ (uint64_t)(v14), 64);
        v10 = v15;
        v16 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
        v9 = v16;
    }
    return v10;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_3ids_firsts(const mk_slice_uint64_t *v0, uint64_t v1) {
    return mk_fn6((mk_slice_uint64_t *)v0, v1);
}
