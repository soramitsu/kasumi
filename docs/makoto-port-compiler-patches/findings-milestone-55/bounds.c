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
static uint64_t mk_fn6(mk_slice_uint8_t *v0, uint32_t v1);
static uint64_t mk_fn7(mk_slice_uint8_t *v0, uint64_t v1);
static uint64_t mk_fn8(mk_slice_uint8_t *v0, uint32_t v1);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint64_t mk_fn6(mk_slice_uint8_t *v0, uint32_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v6, v7, v9, v10, v11;
    MK_UNUSED_LOCAL uint8_t v4, v8;
    v2 = mk_i_narrow((uint64_t)(v1), 64);
    v3 = ((v2) < (*v0).len ? (v2) : (v2) % ((*v0).len + ((*v0).len == 0)));
    v4 = (*v0).data[v3];
    v5 = mk_i_narrow((uint64_t)(v4), 64);
    v6 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
    v7 = ((v6) < (*v0).len ? (v6) : (v6) % ((*v0).len + ((*v0).len == 0)));
    v8 = (*v0).data[v7];
    v9 = mk_i_narrow((uint64_t)(v8), 64);
    v10 = mk_i_narrow((uint64_t)(v9) << ((uint64_t)(UINT64_C(8)) & 63U), 64);
    v11 = mk_i_narrow((uint64_t)(v5) | (uint64_t)(v10), 64);
    return v11;
}
static uint64_t mk_fn7(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v5, v7, v8, v9, v11, v12, v13;
    MK_UNUSED_LOCAL uint8_t v4, v6, v10;
    v2 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(2)), 64);
    v3 = (*v0).len;
    v4 = ((uint64_t)(v2) > (uint64_t)(v3));
    if (v4) {
        return UINT64_C(0);
    }
    v5 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    v6 = (*v0).data[v5];
    v7 = mk_i_narrow((uint64_t)(v6), 64);
    v8 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v9 = ((v8) < (*v0).len ? (v8) : (v8) % ((*v0).len + ((*v0).len == 0)));
    v10 = (*v0).data[v9];
    v11 = mk_i_narrow((uint64_t)(v10), 64);
    v12 = mk_i_narrow((uint64_t)(v11) << ((uint64_t)(UINT64_C(8)) & 63U), 64);
    v13 = mk_i_narrow((uint64_t)(v7) | (uint64_t)(v12), 64);
    return v13;
}
static uint64_t mk_fn8(mk_slice_uint8_t *v0, uint32_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v4, v6, v8, v9, v10, v12, v13, v14;
    MK_UNUSED_LOCAL uint8_t v5, v7, v11;
    v2 = mk_i_narrow((uint64_t)(v1), 64);
    v3 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(2)), 64);
    v4 = (*v0).len;
    v5 = ((uint64_t)(v3) > (uint64_t)(v4));
    if (v5) {
        return UINT64_C(0);
    }
    v6 = ((v2) < (*v0).len ? (v2) : (v2) % ((*v0).len + ((*v0).len == 0)));
    v7 = (*v0).data[v6];
    v8 = mk_i_narrow((uint64_t)(v7), 64);
    v9 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
    v10 = ((v9) < (*v0).len ? (v9) : (v9) % ((*v0).len + ((*v0).len == 0)));
    v11 = (*v0).data[v10];
    v12 = mk_i_narrow((uint64_t)(v11), 64);
    v13 = mk_i_narrow((uint64_t)(v12) << ((uint64_t)(UINT64_C(8)) & 63U), 64);
    v14 = mk_i_narrow((uint64_t)(v8) | (uint64_t)(v13), 64);
    return v14;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
}
__attribute__((visibility("default"))) uint64_t makoto_5repro_6bounds_plain(const mk_slice_uint8_t *v0, uint32_t v1) {
    return mk_fn6((mk_slice_uint8_t *)v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_5repro_6bounds_wrapping(const mk_slice_uint8_t *v0, uint64_t v1) {
    return mk_fn7((mk_slice_uint8_t *)v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_5repro_6bounds_guarded(const mk_slice_uint8_t *v0, uint32_t v1) {
    return mk_fn8((mk_slice_uint8_t *)v0, v1);
}
