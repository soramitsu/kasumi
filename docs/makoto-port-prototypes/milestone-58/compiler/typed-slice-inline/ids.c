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
typedef struct { uint8_t *data; uint64_t len; } mk_slice_uint8_t;
_Static_assert(offsetof(mk_slice_uint8_t, data) == 0 && offsetof(mk_slice_uint8_t, len) == 8 && sizeof(mk_slice_uint8_t) == 16, "mk_slice_uint8_t layout");

static mk_unit mk_fn5(void);
static uint64_t mk_fn6(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1);
static uint64_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint64_t mk_fn6(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint64_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v4, v7, v9, v10, v11, v12, v14, v15, v16;
    MK_UNUSED_LOCAL uint8_t v5, v6, v8, v13;
    v2 = UINT64_C(0);
    v3 = UINT64_C(0);
    for (;;) {
        v4 = (*v0).len;
        v5 = ((uint64_t)(v2) < (uint64_t)(v4));
        if (v5) {
            v7 = (*v1).len;
            v8 = ((uint64_t)(v2) < (uint64_t)(v7));
            v6 = v8;
        }
        else {
            v6 = 0;
        }
        if (!(v6)) break;
        v9 = ((v2) < (*v0).len ? (v2) : (v2) % ((*v0).len + ((*v0).len == 0)));
        v10 = (*v0).data[v9];
        v11 = ((v2) < (*v1).len ? (v2) : (v2) % ((*v1).len + ((*v1).len == 0)));
        v12 = (*v1).data[v11];
        v13 = ((v10) == (v12));
        if (v13) {
            v14 = UINT64_C(1);
        }
        else {
            v14 = UINT64_C(0);
        }
        v15 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(v14), 64);
        v3 = v15;
        v16 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
        v2 = v16;
    }
    return v3;
}
static uint64_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v4, v7, v9, v11, v14, v15, v16;
    MK_UNUSED_LOCAL uint8_t v5, v6, v8, v10, v12, v13;
    v2 = UINT64_C(0);
    v3 = UINT64_C(0);
    for (;;) {
        v4 = (*v0).len;
        v5 = ((uint64_t)(v2) < (uint64_t)(v4));
        if (v5) {
            v7 = (*v1).len;
            v8 = ((uint64_t)(v2) < (uint64_t)(v7));
            v6 = v8;
        }
        else {
            v6 = 0;
        }
        if (!(v6)) break;
        v9 = ((v2) < (*v0).len ? (v2) : (v2) % ((*v0).len + ((*v0).len == 0)));
        v10 = (*v0).data[v9];
        v11 = ((v2) < (*v1).len ? (v2) : (v2) % ((*v1).len + ((*v1).len == 0)));
        v12 = (*v1).data[v11];
        v13 = ((v10) == (v12));
        if (v13) {
            v14 = UINT64_C(1);
        }
        else {
            v14 = UINT64_C(0);
        }
        v15 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(v14), 64);
        v3 = v15;
        v16 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
        v2 = v16;
    }
    return v3;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_3ids_same(const mk_slice_uint64_t *v0, const mk_slice_uint64_t *v1) {
    return mk_fn6((mk_slice_uint64_t *)v0, (mk_slice_uint64_t *)v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_3ids_same_bytes(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1) {
    return mk_fn7((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1);
}
