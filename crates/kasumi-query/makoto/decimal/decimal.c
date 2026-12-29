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
static uint32_t mk_fn6(mk_slice_uint8_t *v0, uint64_t *v1, uint64_t *v2);
static uint32_t mk_fn7(mk_slice_uint8_t *v0, uint64_t v1);
static uint32_t mk_fn8(mk_slice_uint8_t *v0);

static inline uint64_t mk_i_mask(unsigned width) {
    return UINT64_MAX >> ((64U - width) & 63U);
}

static inline uint64_t mk_i_narrow(uint64_t x, unsigned width) {
    return x & mk_i_mask(width);
}

static inline uint64_t mk_i_neg(uint64_t x, unsigned width) {
    return mk_i_narrow(UINT64_C(0) - x, width);
}

static inline uint64_t mk_i_udivrem(uint64_t a, uint64_t b, int remainder) {
    if (b == 0) return 0;
    return remainder ? a % b : a / b;
}



static mk_unit mk_fn5(void) {
    return (mk_unit){0};
}
static uint32_t mk_fn6(mk_slice_uint8_t *v0, uint64_t *v1, uint64_t *v2) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v15, v16, v28, v29, v45;
    MK_UNUSED_LOCAL uint64_t v3, v6, v8, v11, v12, v13, v14, v17, v19, v24, v26, v27, v35, v36, v44, v46;
    MK_UNUSED_LOCAL uint64_t v47, v50, v51, v52, v53, v54;
    MK_UNUSED_LOCAL uint8_t v4, v5, v7, v9, v10, v18, v20, v21, v22, v23, v25, v30, v31, v32, v33, v34;
    MK_UNUSED_LOCAL uint8_t v37, v38, v39, v40, v41, v42, v43, v48, v49;
    v3 = (*v0).len;
    v4 = ((v3) == (UINT64_C(0)));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = (*v0).len;
        v7 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(20)));
        v5 = v7;
    }
    if (v5) {
        return UINT64_C(0);
    }
    v8 = ((UINT64_C(0)) < (*v0).len ? (UINT64_C(0)) : (UINT64_C(0)) % ((*v0).len + ((*v0).len == 0)));
    v9 = (*v0).data[v8];
    v10 = ((v9) == (UINT64_C(45)));
    if (v10) {
        v11 = UINT64_C(1);
    }
    else {
        v11 = UINT64_C(0);
    }
    v12 = v11;
    v13 = v12;
    v14 = UINT64_C(0);
    v15 = UINT64_C(0);
    v16 = UINT64_C(0);
    for (;;) {
        v17 = (*v0).len;
        v18 = ((uint64_t)(v13) < (uint64_t)(v17));
        if (!(v18)) break;
        v19 = ((v13) < (*v0).len ? (v13) : (v13) % ((*v0).len + ((*v0).len == 0)));
        v20 = (*v0).data[v19];
        v21 = ((uint64_t)(v20) >= (uint64_t)(UINT64_C(48)));
        if (v21) {
            v23 = ((uint64_t)(v20) <= (uint64_t)(UINT64_C(57)));
            v22 = v23;
        }
        else {
            v22 = 0;
        }
        if (v22) {
            v24 = mk_i_narrow((uint64_t)(v14) * (uint64_t)(UINT64_C(10)), 64);
            v25 = mk_i_narrow((uint64_t)(v20) - (uint64_t)(UINT64_C(48)), 8);
            v26 = mk_i_narrow((uint64_t)(v25), 64);
            v27 = mk_i_narrow((uint64_t)(v24) + (uint64_t)(v26), 64);
            v14 = v27;
            v28 = v15;
            v29 = mk_i_narrow((uint64_t)(v28) + (uint64_t)(UINT64_C(1)), 32);
            v15 = v29;
        }
        else {
            v30 = ((v20) == (UINT64_C(46)));
            if (v30) {
                v32 = ((v16) == (UINT64_C(0)));
                v31 = v32;
            }
            else {
                v31 = 0;
            }
            if (v31) {
                v34 = ((uint64_t)(v15) > (uint64_t)(UINT64_C(0)));
                v33 = v34;
            }
            else {
                v33 = 0;
            }
            if (v33) {
                v16 = v15;
            }
            else {
                return UINT64_C(0);
            }
        }
        v35 = v13;
        v36 = mk_i_narrow((uint64_t)(v35) + (uint64_t)(UINT64_C(1)), 64);
        v13 = v36;
    }
    v37 = ((v16) == (v15));
    if (v37) {
        v38 = 1;
    }
    else {
        v39 = ((uint64_t)(v15) > (uint64_t)(UINT64_C(18)));
        v38 = v39;
    }
    if (v38) {
        v40 = 1;
    }
    else {
        v41 = ((uint64_t)(v14) >= (uint64_t)(UINT64_C(1000000000000000000)));
        v40 = v41;
    }
    if (v40) {
        return UINT64_C(0);
    }
    v42 = ((v14) == (UINT64_C(0)));
    if (v42) {
        (*v1) = UINT64_C(0);
        (*v2) = UINT64_C(0);
        return UINT64_C(1);
    }
    v43 = ((v16) == (UINT64_C(0)));
    if (v43) {
        v44 = UINT64_C(0);
    }
    else {
        v45 = mk_i_narrow((uint64_t)(v15) - (uint64_t)(v16), 32);
        v44 = mk_i_narrow((uint64_t)(v45), 64);
    }
    v46 = v44;
    for (;;) {
        v47 = mk_i_udivrem(v14, UINT64_C(10), 1);
        v48 = ((v47) == (UINT64_C(0)));
        if (!(v48)) break;
        v49 = ((v46) == (UINT64_C(18446744073709551599)));
        if (v49) {
            return UINT64_C(0);
        }
        v50 = mk_i_udivrem(v14, UINT64_C(10), 0);
        v14 = v50;
        v51 = v46;
        v52 = mk_i_narrow((uint64_t)(v51) - (uint64_t)(UINT64_C(1)), 64);
        v46 = v52;
    }
    v53 = mk_i_narrow((uint64_t)(v14), 64);
    if (v10) {
        v54 = mk_i_neg(v53, 64);
    }
    else {
        v54 = v53;
    }
    (*v1) = v54;
    (*v2) = v46;
    return UINT64_C(1);
}
static uint32_t mk_fn7(mk_slice_uint8_t *v0, uint64_t v1) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v4, v6, v10, v11, v12, v15, v16, v17, v18, v20, v25, v27, v28, v30, v31;
    MK_UNUSED_LOCAL uint8_t v3, v5, v7, v8, v9, v13, v14, v19, v21, v22, v23, v24, v26, v29, v32;
    v2 = (*v0).len;
    v3 = ((uint64_t)(v1) >= (uint64_t)(v2));
    if (v3) {
        return UINT64_C(3);
    }
    v4 = ((v1) < (*v0).len ? (v1) : (v1) % ((*v0).len + ((*v0).len == 0)));
    v5 = (*v0).data[v4];
    v6 = v1;
    v7 = ((v5) == (UINT64_C(43)));
    if (v7) {
        v8 = 1;
    }
    else {
        v9 = ((v5) == (UINT64_C(45)));
        v8 = v9;
    }
    if (v8) {
        v10 = v6;
        v11 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 64);
        v6 = v11;
    }
    v12 = (*v0).len;
    v13 = ((v6) == (v12));
    if (v13) {
        return UINT64_C(3);
    }
    v14 = ((v5) == (UINT64_C(45)));
    if (v14) {
        v15 = UINT64_C(2147483648);
    }
    else {
        v15 = UINT64_C(2147483647);
    }
    v16 = v15;
    v17 = UINT64_C(0);
    for (;;) {
        v18 = (*v0).len;
        v19 = ((uint64_t)(v6) < (uint64_t)(v18));
        if (!(v19)) break;
        v20 = v6;
        v21 = (*v0).data[v20];
        v22 = ((uint64_t)(v21) < (uint64_t)(UINT64_C(48)));
        if (v22) {
            v23 = 1;
        }
        else {
            v24 = ((uint64_t)(v21) > (uint64_t)(UINT64_C(57)));
            v23 = v24;
        }
        if (v23) {
            return UINT64_C(3);
        }
        v25 = mk_i_narrow((uint64_t)(v17) * (uint64_t)(UINT64_C(10)), 64);
        v26 = mk_i_narrow((uint64_t)(v21) - (uint64_t)(UINT64_C(48)), 8);
        v27 = mk_i_narrow((uint64_t)(v26), 64);
        v28 = mk_i_narrow((uint64_t)(v25) + (uint64_t)(v27), 64);
        v17 = v28;
        v29 = ((uint64_t)(v17) > (uint64_t)(v16));
        if (v29) {
            return UINT64_C(3);
        }
        v30 = v6;
        v31 = mk_i_narrow((uint64_t)(v30) + (uint64_t)(UINT64_C(1)), 64);
        v6 = v31;
    }
    v32 = ((uint64_t)(v17) > (uint64_t)(UINT64_C(1000)));
    if (v32) {
        return UINT64_C(4);
    }
    return UINT64_C(0);
}
static uint32_t mk_fn8(mk_slice_uint8_t *v0) {
    mk_slice_uint8_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    MK_UNUSED_LOCAL uint32_t v13;
    MK_UNUSED_LOCAL uint64_t v1, v3, v4, v5, v7, v12, v18, v19, v20, v21;
    MK_UNUSED_LOCAL uint8_t v2, v6, v8, v9, v10, v11, v14, v15, v16, v17;
    v1 = (*v0).len;
    v2 = ((uint64_t)(v1) > (uint64_t)(UINT64_C(256)));
    if (v2) {
        return UINT64_C(1);
    }
    v3 = UINT64_C(0);
    v4 = UINT64_C(0);
    for (;;) {
        v5 = (*v0).len;
        v6 = ((uint64_t)(v3) < (uint64_t)(v5));
        if (!(v6)) break;
        v7 = ((v3) < (*v0).len ? (v3) : (v3) % ((*v0).len + ((*v0).len == 0)));
        v8 = (*v0).data[v7];
        v9 = ((v8) == (UINT64_C(101)));
        if (v9) {
            v10 = 1;
        }
        else {
            v11 = ((v8) == (UINT64_C(69)));
            v10 = v11;
        }
        if (v10) {
            v12 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
            v13 = mk_fn7(&((*v0)), v12);
            return v13;
        }
        v14 = ((uint64_t)(v8) >= (uint64_t)(UINT64_C(48)));
        if (v14) {
            v16 = ((uint64_t)(v8) <= (uint64_t)(UINT64_C(57)));
            v15 = v16;
        }
        else {
            v15 = 0;
        }
        if (v15) {
            v17 = ((v4) == (UINT64_C(100)));
            if (v17) {
                return UINT64_C(2);
            }
            v18 = v4;
            v19 = mk_i_narrow((uint64_t)(v18) + (uint64_t)(UINT64_C(1)), 64);
            v4 = v19;
        }
        v20 = v3;
        v21 = mk_i_narrow((uint64_t)(v20) + (uint64_t)(UINT64_C(1)), 64);
        v3 = v21;
    }
    return UINT64_C(0);
}
static __attribute__((unused)) void mk_library_inventory(void) {
    (void)&mk_fn5;
    (void)&mk_fn6;
    (void)&mk_fn7;
    (void)&mk_fn8;
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_7decimal_short_parts(const mk_slice_uint8_t *v0, uint64_t *v1, uint64_t *v2) {
    return mk_fn6((mk_slice_uint8_t *)v0, v1, v2);
}
__attribute__((visibility("default"))) uint32_t makoto_6kasumi_7decimal_limits(const mk_slice_uint8_t *v0) {
    return mk_fn8((mk_slice_uint8_t *)v0);
}
