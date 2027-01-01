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
static uint8_t mk_fn6(uint8_t v0, uint8_t v1, uint8_t v2);
static inline __attribute__((always_inline)) uint8_t mk_fn7(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1);
static inline __attribute__((always_inline)) uint8_t mk_fn8(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint8_t v2, mk_slice_uint8_t *v3, uint8_t v4, mk_slice_uint8_t *v5, uint8_t v6);
static uint8_t mk_fn9(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint8_t v2);
static uint64_t mk_fn10(uint8_t v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint8_t mk_fn6(uint8_t v0, uint8_t v1, uint8_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    v3 = ((v0) == (UINT64_C(0)));
    if (v3) {
        v4 = ((v2) == (UINT64_C(0)));
        if (v4) {
            return UINT64_C(1);
        }
        return UINT64_C(0);
    }
    return v1;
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
static inline __attribute__((always_inline)) uint8_t mk_fn8(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint8_t v2, mk_slice_uint8_t *v3, uint8_t v4, mk_slice_uint8_t *v5, uint8_t v6) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view3 = *v3;
    v3 = &view3;
    mk_slice_uint8_t view5 = *v5;
    v5 = &view5;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    MK_UNUSED_LOCAL uint64_t v7, v10, v28;
    MK_UNUSED_LOCAL uint8_t v8, v9, v11, v12, v14, v15, v16, v17, v18, v19, v20, v22, v23, v24, v25, v26;
    MK_UNUSED_LOCAL uint8_t v27, v29, v31, v32, v33, v34, v35, v36, v37;
    v7 = (*v0).len;
    v8 = ((v7) == (UINT64_C(0)));
    if (v8) {
        v9 = 1;
    }
    else {
        v10 = (*v0).len;
        v11 = ((uint64_t)(v10) > (uint64_t)(UINT64_C(720)));
        v9 = v11;
    }
    if (v9) {
        return UINT64_C(0);
    }
    v12 = !(((v2) == (UINT64_C(0))));
    if (v12) {
        v14 = mk_fn7(&((*v0)), &((*v1)));
        v15 = ((v14) == (UINT64_C(0)));
        if (v15) {
            v16 = 1;
        }
        else {
            v17 = ((v2) == (UINT64_C(2)));
            if (v17) {
                v19 = ((v14) == (UINT64_C(1)));
                v18 = v19;
            }
            else {
                v18 = 0;
            }
            v16 = v18;
        }
        if (v16) {
            return UINT64_C(0);
        }
    }
    v20 = !(((v4) == (UINT64_C(0))));
    if (v20) {
        v22 = mk_fn7(&((*v0)), &((*v3)));
        v23 = ((v22) == (UINT64_C(2)));
        if (v23) {
            v24 = 1;
        }
        else {
            v25 = ((v4) == (UINT64_C(2)));
            if (v25) {
                v27 = ((v22) == (UINT64_C(1)));
                v26 = v27;
            }
            else {
                v26 = 0;
            }
            v24 = v26;
        }
        if (v24) {
            return UINT64_C(0);
        }
    }
    v28 = (*v5).len;
    v29 = !(((v28) == (UINT64_C(0))));
    if (v29) {
        v31 = mk_fn7(&((*v0)), &((*v5)));
        v32 = ((v6) == (UINT64_C(0)));
        if (v32) {
            v34 = !(((v31) == (UINT64_C(2))));
            v33 = v34;
        }
        else {
            v33 = 0;
        }
        if (v33) {
            return UINT64_C(0);
        }
        v35 = !(((v6) == (UINT64_C(0))));
        if (v35) {
            v37 = !(((v31) == (UINT64_C(0))));
            v36 = v37;
        }
        else {
            v36 = 0;
        }
        if (v36) {
            return UINT64_C(0);
        }
    }
    return UINT64_C(1);
}
static uint8_t mk_fn9(mk_slice_uint8_t *v0, mk_slice_uint8_t *v1, uint8_t v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    v3 = mk_fn8(&((*v0)), &((*v0)), UINT64_C(0), &((*v0)), UINT64_C(0), &((*v1)), v2);
    return v3;
}
static uint64_t mk_fn10(uint8_t v0, mk_slice_uint8_t *v1, mk_slice_uint8_t *v2) {
    mk_slice_uint8_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint8_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v5, v9, v10, v11, v13, v15, v17, v18, v19, v21, v23, v24, v25, v26, v27;
    MK_UNUSED_LOCAL uint64_t v28, v30, v31, v32, v33, v35, v36;
    MK_UNUSED_LOCAL uint8_t v4, v6, v7, v8, v12, v14, v16, v20, v22, v29, v34;
    v3 = (*v2).len;
    v4 = ((v3) == (UINT64_C(0)));
    if (v4) {
        return UINT64_C(0);
    }
    v5 = ((UINT64_C(0)) < (*v2).len ? (UINT64_C(0)) : (UINT64_C(0)) % ((*v2).len + ((*v2).len == 0)));
    (*v2).data[v5] = v0;
    v6 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(4)));
    if (v6) {
        v7 = 1;
    }
    else {
        v8 = ((uint64_t)(v0) > (uint64_t)(UINT64_C(5)));
        v7 = v8;
    }
    if (v7) {
        return UINT64_C(1);
    }
    v9 = UINT64_C(1);
    v10 = UINT64_C(0);
    for (;;) {
        v11 = (*v1).len;
        v12 = ((uint64_t)(v10) < (uint64_t)(v11));
        if (!(v12)) break;
        v13 = (*v2).len;
        v14 = ((v9) == (v13));
        if (v14) {
            return UINT64_C(0);
        }
        v15 = ((v10) < (*v1).len ? (v10) : (v10) % ((*v1).len + ((*v1).len == 0)));
        v16 = (*v1).data[v15];
        v17 = ((v9) < (*v2).len ? (v9) : (v9) % ((*v2).len + ((*v2).len == 0)));
        (*v2).data[v17] = v16;
        v18 = v9;
        v19 = mk_i_narrow((uint64_t)(v18) + (uint64_t)(UINT64_C(1)), 64);
        v9 = v19;
        v20 = ((v16) == (UINT64_C(0)));
        if (v20) {
            v21 = (*v2).len;
            v22 = ((v9) == (v21));
            if (v22) {
                return UINT64_C(0);
            }
            v23 = ((v9) < (*v2).len ? (v9) : (v9) % ((*v2).len + ((*v2).len == 0)));
            (*v2).data[v23] = UINT64_C(255);
            v24 = v9;
            v25 = mk_i_narrow((uint64_t)(v24) + (uint64_t)(UINT64_C(1)), 64);
            v9 = v25;
        }
        v26 = v10;
        v27 = mk_i_narrow((uint64_t)(v26) + (uint64_t)(UINT64_C(1)), 64);
        v10 = v27;
    }
    v28 = (*v2).len;
    v29 = ((v9) == (v28));
    if (v29) {
        return UINT64_C(0);
    }
    v30 = ((v9) < (*v2).len ? (v9) : (v9) % ((*v2).len + ((*v2).len == 0)));
    (*v2).data[v30] = UINT64_C(0);
    v31 = v9;
    v32 = mk_i_narrow((uint64_t)(v31) + (uint64_t)(UINT64_C(1)), 64);
    v9 = v32;
    v33 = (*v2).len;
    v34 = ((v9) == (v33));
    if (v34) {
        return UINT64_C(0);
    }
    v35 = ((v9) < (*v2).len ? (v9) : (v9) % ((*v2).len + ((*v2).len == 0)));
    (*v2).data[v35] = UINT64_C(1);
    v36 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
    return v36;
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
    (void)&mk_fn9;
    (void)&mk_fn10;
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5tuple_inclusive(uint8_t v0, uint8_t v1, uint8_t v2) {
    return mk_fn6(v0, v1, v2);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5tuple_compare(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1) {
    return mk_fn7((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5tuple_valid_row(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint8_t v2, const mk_slice_uint8_t *v3, uint8_t v4, const mk_slice_uint8_t *v5, uint8_t v6) {
    return mk_fn8((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2, (mk_slice_uint8_t *)v3, v4, (mk_slice_uint8_t *)v5, v6);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5tuple_valid_step(const mk_slice_uint8_t *v0, const mk_slice_uint8_t *v1, uint8_t v2) {
    return mk_fn9((mk_slice_uint8_t *)v0, (mk_slice_uint8_t *)v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_5tuple_part(uint8_t v0, const mk_slice_uint8_t *v1, mk_slice_uint8_t *v2) {
    return mk_fn10(v0, (mk_slice_uint8_t *)v1, v2);
}
