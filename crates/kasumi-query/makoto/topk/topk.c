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
typedef struct { uint32_t *data; uint64_t len; } mk_slice_uint32_t;
_Static_assert(offsetof(mk_slice_uint32_t, data) == 0 && offsetof(mk_slice_uint32_t, len) == 8 && sizeof(mk_slice_uint32_t) == 16, "mk_slice_uint32_t layout");
typedef struct { uint64_t f0; uint64_t f1; uint64_t f2; uint64_t f3; uint64_t f4; uint64_t f5; } mk_s0;
_Static_assert(offsetof(mk_s0, f0) == 0, "mk_s0 layout");
typedef struct { uint64_t f0; uint64_t f1; uint64_t f2; } mk_s1;
_Static_assert(offsetof(mk_s1, f0) == 0, "mk_s1 layout");

static mk_unit mk_fn5(void);
static uint8_t mk_fn6(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1, mk_slice_uint32_t *v2, mk_s0 *restrict v3);
static uint64_t mk_fn7(mk_slice_uint64_t *v0, mk_s1 *restrict v1, uint64_t v2);
static uint64_t mk_fn8(mk_slice_uint64_t *v0, uint64_t v1);
static mk_unit mk_fn9(mk_slice_uint64_t *v0, uint64_t v1);
static mk_unit mk_fn10(mk_slice_uint64_t *v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn11(uint64_t v0, uint64_t v1, uint64_t v2);
static uint8_t mk_fn12(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1, mk_slice_uint32_t *v2, mk_s0 *restrict v3);
static uint8_t mk_fn13(uint64_t v0, uint64_t v1, uint64_t v2);
static uint8_t mk_fn14(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1, mk_slice_uint32_t *v2, mk_s0 *restrict v3);
static uint64_t mk_fn15(mk_slice_uint64_t *v0, uint64_t v1);
static uint64_t mk_fn16(mk_slice_uint64_t *v0, mk_s1 *restrict v1, uint64_t v2);
static uint64_t mk_fn17(mk_slice_uint64_t *v0, mk_s1 *restrict v1, uint64_t v2);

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
static uint8_t mk_fn6(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1, mk_slice_uint32_t *v2, mk_s0 *restrict v3) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint64_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v4, v7, v10, v11, v14, v15, v16, v19, v20, v21, v24, v25, v26, v29, v32, v33;
    MK_UNUSED_LOCAL uint64_t v35, v36, v42, v43;
    MK_UNUSED_LOCAL uint8_t v5, v6, v8, v9, v12, v13, v17, v18, v22, v23, v27, v28, v30, v31, v34, v37;
    MK_UNUSED_LOCAL uint8_t v38, v39, v40, v41, v44, v45;
    v4 = (*v3).f0;
    v5 = ((v4) == (UINT64_C(0)));
    if (v5) {
        v6 = 1;
    }
    else {
        v7 = (*v3).f0;
        v8 = ((uint64_t)(v7) > (uint64_t)(UINT64_C(65536)));
        v6 = v8;
    }
    if (v6) {
        v9 = 1;
    }
    else {
        v10 = (*v3).f2;
        v11 = (*v3).f0;
        v12 = ((uint64_t)(v10) > (uint64_t)(v11));
        v9 = v12;
    }
    if (v9) {
        v13 = 1;
    }
    else {
        v14 = (*v3).f2;
        v15 = ((*v0)).len;
        v16 = mk_i_narrow((uint64_t)(v15), 64);
        v17 = ((uint64_t)(v14) > (uint64_t)(v16));
        v13 = v17;
    }
    if (v13) {
        v18 = 1;
    }
    else {
        v19 = ((*v0)).len;
        v20 = mk_i_narrow((uint64_t)(v19), 64);
        v21 = (*v3).f0;
        v22 = ((uint64_t)(v20) > (uint64_t)(v21));
        v18 = v22;
    }
    if (v18) {
        v23 = 1;
    }
    else {
        v24 = (*v3).f4;
        v25 = ((*v1)).len;
        v26 = mk_i_narrow((uint64_t)(v25), 64);
        v27 = ((uint64_t)(v24) > (uint64_t)(v26));
        v23 = v27;
    }
    if (v23) {
        v28 = 1;
    }
    else {
        v29 = ((*v1)).len;
        v30 = ((uint64_t)(v29) > (uint64_t)(UINT64_C(65536)));
        v28 = v30;
    }
    if (v28) {
        v31 = 1;
    }
    else {
        v32 = ((*v1)).len;
        v33 = ((*v2)).len;
        v34 = ((uint64_t)(v32) > (uint64_t)(v33));
        v31 = v34;
    }
    if (v31) {
        return UINT64_C(4);
    }
    (*v3).f5 = UINT64_C(0);
    v35 = (*v3).f2;
    v36 = (*v3).f0;
    v37 = ((uint64_t)(v35) < (uint64_t)(v36));
    if (v37) {
        v38 = mk_fn12(&((*v0)), &((*v1)), &((*v2)), &((*v3)));
        v39 = v38;
        v40 = !(((v39) == (UINT64_C(0))));
        if (v40) {
            v41 = 1;
        }
        else {
            v42 = (*v3).f2;
            v43 = (*v3).f0;
            v44 = ((uint64_t)(v42) < (uint64_t)(v43));
            v41 = v44;
        }
        if (v41) {
            return v39;
        }
    }
    v45 = mk_fn14(&((*v0)), &((*v1)), &((*v2)), &((*v3)));
    return v45;
}
static uint64_t mk_fn7(mk_slice_uint64_t *v0, mk_s1 *restrict v1, uint64_t v2) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v6, v7, v8, v11, v12, v13, v19, v21, v22, v23, v26, v28;
    MK_UNUSED_LOCAL uint8_t v4, v5, v9, v10, v14, v15, v16, v17, v18, v20, v24, v25, v27;
    v3 = ((*v0)).len;
    v4 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(4294967296)));
    if (v4) {
        v5 = 1;
    }
    else {
        v6 = (*v1).f1;
        v7 = ((*v0)).len;
        v8 = mk_i_narrow((uint64_t)(v7), 64);
        v9 = ((uint64_t)(v6) > (uint64_t)(v8));
        v5 = v9;
    }
    if (v5) {
        v10 = 1;
    }
    else {
        v11 = (*v1).f0;
        v12 = (*v1).f1;
        v13 = mk_i_udivrem(v12, UINT64_C(2), 0);
        v14 = ((uint64_t)(v11) > (uint64_t)(v13));
        v10 = v14;
    }
    if (v10) {
        v15 = 1;
    }
    else {
        v16 = ((v2) == (UINT64_C(0)));
        v15 = v16;
    }
    if (v15) {
        v17 = 1;
    }
    else {
        v18 = ((uint64_t)(v2) > (uint64_t)(UINT64_C(4294967296)));
        v17 = v18;
    }
    if (v17) {
        return UINT64_C(0);
    }
    v19 = (*v1).f0;
    v20 = ((uint64_t)(v19) > (uint64_t)(UINT64_C(0)));
    if (v20) {
        v21 = mk_fn16(&((*v0)), &((*v1)), v2);
        return v21;
    }
    v22 = (*v1).f1;
    v23 = (*v1).f2;
    v24 = ((uint64_t)(v22) <= (uint64_t)(v23));
    if (v24) {
        v25 = 1;
    }
    else {
        v26 = (*v1).f1;
        v27 = ((uint64_t)(v26) <= (uint64_t)(UINT64_C(1)));
        v25 = v27;
    }
    if (v25) {
        return UINT64_C(0);
    }
    v28 = mk_fn17(&((*v0)), &((*v1)), v2);
    return v28;
}
static uint64_t mk_fn8(mk_slice_uint64_t *v0, uint64_t v1) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v6, v7, v8, v9, v10, v12;
    MK_UNUSED_LOCAL uint8_t v4, v5, v11;
    v2 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    v3 = ((*v0)).len;
    v4 = ((uint64_t)(v2) < (uint64_t)(v3));
    if (v4) {
        v6 = ((v1) < ((*v0)).len ? (v1) : (v1) % (((*v0)).len + (((*v0)).len == 0)));
        v7 = (*v0).data[v6];
        v8 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
        v9 = ((v8) < ((*v0)).len ? (v8) : (v8) % (((*v0)).len + (((*v0)).len == 0)));
        v10 = (*v0).data[v9];
        v11 = ((uint64_t)(v7) <= (uint64_t)(v10));
        v5 = v11;
    }
    else {
        v5 = 0;
    }
    if (v5) {
        v12 = mk_i_narrow((uint64_t)(v1) + (uint64_t)(UINT64_C(1)), 64);
    }
    else {
        v12 = v1;
    }
    return v12;
}
static mk_unit mk_fn9(mk_slice_uint64_t *v0, uint64_t v1) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v4, v7, v9, v10, v11, v12, v15, v16, v17, v18, v19, v22;
    MK_UNUSED_LOCAL uint8_t v5, v6, v8, v14, v20;
    v2 = UINT64_C(0);
    v3 = UINT64_C(1);
    for (;;) {
        v4 = ((*v0)).len;
        v5 = ((uint64_t)(v3) < (uint64_t)(v4));
        if (v5) {
            v7 = ((*v0)).len;
            v8 = ((uint64_t)(v2) < (uint64_t)(v7));
            v6 = v8;
        }
        else {
            v6 = 0;
        }
        if (!(v6)) break;
        v9 = mk_fn8(&((*v0)), v3);
        v10 = v9;
        v11 = ((v10) < ((*v0)).len ? (v10) : (v10) % (((*v0)).len + (((*v0)).len == 0)));
        v12 = (*v0).data[v11];
        v14 = ((uint64_t)(v1) >= (uint64_t)(v12));
        if (v14) {
            v15 = ((v2) < ((*v0)).len ? (v2) : (v2) % (((*v0)).len + (((*v0)).len == 0)));
            (*v0).data[v15] = v1;
            return (mk_unit){0};
        }
        v16 = ((v2) < ((*v0)).len ? (v2) : (v2) % (((*v0)).len + (((*v0)).len == 0)));
        (*v0).data[v16] = v12;
        v2 = v10;
        v17 = mk_i_narrow((uint64_t)(UINT64_C(2)) * (uint64_t)(v2), 64);
        v18 = mk_i_narrow((uint64_t)(v17) + (uint64_t)(UINT64_C(1)), 64);
        v3 = v18;
    }
    v19 = ((*v0)).len;
    v20 = ((uint64_t)(v2) < (uint64_t)(v19));
    if (v20) {
        v22 = ((v2) < ((*v0)).len ? (v2) : (v2) % (((*v0)).len + (((*v0)).len == 0)));
        (*v0).data[v22] = v1;
    }
    return (mk_unit){0};
}
static mk_unit mk_fn10(mk_slice_uint64_t *v0, uint64_t v1, uint64_t v2) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v6, v8, v9, v10, v11, v14, v15, v16, v19;
    MK_UNUSED_LOCAL uint8_t v4, v5, v7, v13, v17;
    v3 = v1;
    for (;;) {
        v4 = ((uint64_t)(v3) > (uint64_t)(UINT64_C(0)));
        if (v4) {
            v6 = ((*v0)).len;
            v7 = ((uint64_t)(v3) < (uint64_t)(v6));
            v5 = v7;
        }
        else {
            v5 = 0;
        }
        if (!(v5)) break;
        v8 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
        v9 = mk_i_udivrem(v8, UINT64_C(2), 0);
        v10 = ((v9) < ((*v0)).len ? (v9) : (v9) % (((*v0)).len + (((*v0)).len == 0)));
        v11 = (*v0).data[v10];
        v13 = ((uint64_t)(v2) <= (uint64_t)(v11));
        if (v13) {
            v14 = ((v3) < ((*v0)).len ? (v3) : (v3) % (((*v0)).len + (((*v0)).len == 0)));
            (*v0).data[v14] = v2;
            return (mk_unit){0};
        }
        v15 = ((v3) < ((*v0)).len ? (v3) : (v3) % (((*v0)).len + (((*v0)).len == 0)));
        (*v0).data[v15] = v11;
        v3 = v9;
    }
    v16 = ((*v0)).len;
    v17 = ((uint64_t)(v3) < (uint64_t)(v16));
    if (v17) {
        v19 = ((v3) < ((*v0)).len ? (v3) : (v3) % (((*v0)).len + (((*v0)).len == 0)));
        (*v0).data[v19] = v2;
    }
    return (mk_unit){0};
}
static uint64_t mk_fn11(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    v3 = mk_i_narrow((uint64_t)(v0) * (uint64_t)(UINT64_C(68719476736)), 64);
    v4 = mk_i_narrow((uint64_t)(v1) * (uint64_t)(UINT64_C(65536)), 64);
    v5 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(v4), 64);
    v6 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v2), 64);
    return v6;
}
static uint8_t mk_fn12(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1, mk_slice_uint32_t *v2, mk_s0 *restrict v3) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint64_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v39, v40, v41, v42;
    MK_UNUSED_LOCAL uint64_t v4, v5, v6, v7, v8, v9, v10, v12, v18, v19, v20, v21, v22, v23, v29, v30;
    MK_UNUSED_LOCAL uint64_t v33, v34, v35, v36, v38, v43, v44, v45, v46, v50, v51;
    MK_UNUSED_LOCAL uint8_t v11, v13, v14, v15, v16, v17, v24, v25, v26, v27, v28, v31, v32, v47, v48, v49;
    v4 = (*v3).f0;
    v5 = (*v3).f1;
    v6 = (*v3).f2;
    v7 = (*v3).f3;
    v8 = (*v3).f4;
    v9 = mk_i_narrow((uint64_t)(v8), 64);
    v10 = UINT64_C(0);
    v11 = UINT64_C(0);
    if (v10 <= ((*v2)).len && v9 < ((*v1)).len && ((*v1)).len - v9 <= ((*v2)).len - v10) {
        for (;;) {
            v12 = ((*v1)).len;
            v13 = ((uint64_t)(v9) < (uint64_t)(v12));
            if (v13) {
                v15 = ((uint64_t)(v6) < (uint64_t)(v4));
                v14 = v15;
            }
            else {
                v14 = 0;
            }
            if (v14) {
                v17 = ((v11) == (UINT64_C(0)));
                v16 = v17;
            }
            else {
                v16 = 0;
            }
            if (!(v16)) break;
            v18 = ((v9) < ((*v1)).len ? (v9) : (v9) % (((*v1)).len + (((*v1)).len == 0)));
            v19 = (*v1).data[v18];
            v20 = mk_i_udivrem(v19, UINT64_C(4294967296), 0);
            v21 = ((v9) < ((*v1)).len ? (v9) : (v9) % (((*v1)).len + (((*v1)).len == 0)));
            v22 = (*v1).data[v21];
            v23 = mk_i_udivrem(v22, UINT64_C(4294967296), 1);
            v24 = ((v7) == (UINT64_C(0)));
            if (v24) {
                v11 = UINT64_C(1);
            }
            else {
                v25 = ((uint64_t)(v20) > (uint64_t)(v7));
                if (v25) {
                    v11 = UINT64_C(3);
                }
                else {
                    v26 = ((uint64_t)(v20) >= (uint64_t)(UINT64_C(268435456)));
                    if (v26) {
                        v27 = 1;
                    }
                    else {
                        v28 = ((uint64_t)(v23) >= (uint64_t)(UINT64_C(1048576)));
                        v27 = v28;
                    }
                    if (v27) {
                        v11 = UINT64_C(5);
                    }
                    else {
                        v29 = mk_i_narrow((uint64_t)(v6), 64);
                        v30 = ((*v0)).len;
                        v31 = ((uint64_t)(v29) >= (uint64_t)(v30));
                        if (v31) {
                            v11 = UINT64_C(2);
                        }
                        else {
                            v32 = !(((v5) == (UINT64_C(0))));
                            if (v32) {
                                v33 = mk_i_narrow((uint64_t)(UINT64_C(268435455)) - (uint64_t)(v20), 64);
                            }
                            else {
                                v33 = v20;
                            }
                            v34 = v33;
                            v35 = mk_i_narrow((uint64_t)(v6), 64);
                            v36 = mk_fn11(v34, v23, v6);
                            (void)mk_fn10(&((*v0)), v35, v36);
                            v38 = v10;
                            v39 = mk_i_narrow((uint64_t)(v9), 32);
                            v40 = mk_i_narrow((uint64_t)(v39) * (uint64_t)(UINT64_C(65536)), 32);
                            v41 = mk_i_narrow((uint64_t)(v6), 32);
                            v42 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(v41), 32);
                            (*v2).data[v38] = v42;
                            v43 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 64);
                            v10 = v43;
                            v44 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);
                            v6 = v44;
                            v45 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(v20), 64);
                            v7 = v45;
                            v46 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
                            v9 = v46;
                        }
                    }
                }
            }
        }
    }
    else {
        for (;;) {
            v12 = ((*v1)).len;
            v13 = ((uint64_t)(v9) < (uint64_t)(v12));
            if (v13) {
                v15 = ((uint64_t)(v6) < (uint64_t)(v4));
                v14 = v15;
            }
            else {
                v14 = 0;
            }
            if (v14) {
                v17 = ((v11) == (UINT64_C(0)));
                v16 = v17;
            }
            else {
                v16 = 0;
            }
            if (!(v16)) break;
            v18 = ((v9) < ((*v1)).len ? (v9) : (v9) % (((*v1)).len + (((*v1)).len == 0)));
            v19 = (*v1).data[v18];
            v20 = mk_i_udivrem(v19, UINT64_C(4294967296), 0);
            v21 = ((v9) < ((*v1)).len ? (v9) : (v9) % (((*v1)).len + (((*v1)).len == 0)));
            v22 = (*v1).data[v21];
            v23 = mk_i_udivrem(v22, UINT64_C(4294967296), 1);
            v24 = ((v7) == (UINT64_C(0)));
            if (v24) {
                v11 = UINT64_C(1);
            }
            else {
                v25 = ((uint64_t)(v20) > (uint64_t)(v7));
                if (v25) {
                    v11 = UINT64_C(3);
                }
                else {
                    v26 = ((uint64_t)(v20) >= (uint64_t)(UINT64_C(268435456)));
                    if (v26) {
                        v27 = 1;
                    }
                    else {
                        v28 = ((uint64_t)(v23) >= (uint64_t)(UINT64_C(1048576)));
                        v27 = v28;
                    }
                    if (v27) {
                        v11 = UINT64_C(5);
                    }
                    else {
                        v29 = mk_i_narrow((uint64_t)(v6), 64);
                        v30 = ((*v0)).len;
                        v31 = ((uint64_t)(v29) >= (uint64_t)(v30));
                        if (v31) {
                            v11 = UINT64_C(2);
                        }
                        else {
                            v32 = !(((v5) == (UINT64_C(0))));
                            if (v32) {
                                v33 = mk_i_narrow((uint64_t)(UINT64_C(268435455)) - (uint64_t)(v20), 64);
                            }
                            else {
                                v33 = v20;
                            }
                            v34 = v33;
                            v35 = mk_i_narrow((uint64_t)(v6), 64);
                            v36 = mk_fn11(v34, v23, v6);
                            (void)mk_fn10(&((*v0)), v35, v36);
                            v38 = ((v10) < ((*v2)).len ? (v10) : (v10) % (((*v2)).len + (((*v2)).len == 0)));
                            v39 = mk_i_narrow((uint64_t)(v9), 32);
                            v40 = mk_i_narrow((uint64_t)(v39) * (uint64_t)(UINT64_C(65536)), 32);
                            v41 = mk_i_narrow((uint64_t)(v6), 32);
                            v42 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(v41), 32);
                            (*v2).data[v38] = v42;
                            v43 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 64);
                            v10 = v43;
                            v44 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);
                            v6 = v44;
                            v45 = mk_i_narrow((uint64_t)(v7) - (uint64_t)(v20), 64);
                            v7 = v45;
                            v46 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
                            v9 = v46;
                        }
                    }
                }
            }
        }
    }
    v47 = ((v7) == (UINT64_C(0)));
    if (v47) {
        v49 = ((uint64_t)(v6) < (uint64_t)(v4));
        v48 = v49;
    }
    else {
        v48 = 0;
    }
    if (v48) {
        v11 = UINT64_C(1);
    }
    (*v3).f2 = v6;
    (*v3).f3 = v7;
    v50 = mk_i_narrow((uint64_t)(v9), 64);
    (*v3).f4 = v50;
    v51 = mk_i_narrow((uint64_t)(v10), 64);
    (*v3).f5 = v51;
    return v11;
}
static uint8_t mk_fn13(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint8_t v4;
    (void)&v4;
    uint8_t v5;
    (void)&v5;
    uint8_t v6;
    (void)&v6;
    uint8_t v7;
    (void)&v7;
    uint8_t v8;
    (void)&v8;
    uint64_t v9;
    (void)&v9;
    v3 = mk_i_udivrem(v0, UINT64_C(68719476736), 0);
    v4 = ((v2) == (UINT64_C(0)));
    if (v4) {
        v6 = ((v1) == (UINT64_C(0)));
        if (v6) {
            v7 = 1;
        }
        else {
            v8 = ((v3) == (UINT64_C(1)));
            v7 = v8;
        }
        v5 = v7;
    }
    else {
        v9 = mk_i_narrow((uint64_t)(UINT64_C(268435455)) - (uint64_t)(v3), 64);
        v5 = ((uint64_t)(v1) <= (uint64_t)(v9));
    }
    return v5;
}
static uint8_t mk_fn14(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1, mk_slice_uint32_t *v2, mk_s0 *restrict v3) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint64_t view1 = *v1;
    v1 = &view1;
    mk_slice_uint32_t view2 = *v2;
    v2 = &view2;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint32_t v39, v40, v41, v42;
    MK_UNUSED_LOCAL uint64_t v4, v5, v6, v7, v8, v9, v11, v12, v13, v20, v21, v22, v23, v24, v25, v31;
    MK_UNUSED_LOCAL uint64_t v32, v33, v35, v36, v38, v44, v45, v46, v47, v49, v50, v54, v55;
    MK_UNUSED_LOCAL uint8_t v10, v14, v15, v16, v17, v18, v19, v26, v27, v28, v29, v30, v34, v48, v51, v52;
    MK_UNUSED_LOCAL uint8_t v53;
    v4 = (*v3).f1;
    v5 = (*v3).f3;
    v6 = (*v3).f4;
    v7 = mk_i_narrow((uint64_t)(v6), 64);
    v8 = (*v3).f5;
    v9 = mk_i_narrow((uint64_t)(v8), 64);
    v10 = UINT64_C(0);
    v11 = ((UINT64_C(0)) < ((*v0)).len ? (UINT64_C(0)) : (UINT64_C(0)) % (((*v0)).len + (((*v0)).len == 0)));
    v12 = (*v0).data[v11];
    if (v9 <= ((*v2)).len && v7 < ((*v1)).len && ((*v1)).len - v7 <= ((*v2)).len - v9) {
        for (;;) {
            v13 = ((*v1)).len;
            v14 = ((uint64_t)(v7) < (uint64_t)(v13));
            if (v14) {
                v16 = ((v10) == (UINT64_C(0)));
                v15 = v16;
            }
            else {
                v15 = 0;
            }
            if (v15) {
                v18 = mk_fn13(v12, v5, v4);
                v19 = !(v18);
                v17 = v19;
            }
            else {
                v17 = 0;
            }
            if (!(v17)) break;
            v20 = ((v7) < ((*v1)).len ? (v7) : (v7) % (((*v1)).len + (((*v1)).len == 0)));
            v21 = (*v1).data[v20];
            v22 = mk_i_udivrem(v21, UINT64_C(4294967296), 0);
            v23 = ((v7) < ((*v1)).len ? (v7) : (v7) % (((*v1)).len + (((*v1)).len == 0)));
            v24 = (*v1).data[v23];
            v25 = mk_i_udivrem(v24, UINT64_C(4294967296), 1);
            v26 = ((uint64_t)(v22) > (uint64_t)(v5));
            if (v26) {
                v10 = UINT64_C(3);
            }
            else {
                v27 = ((uint64_t)(v22) >= (uint64_t)(UINT64_C(268435456)));
                if (v27) {
                    v28 = 1;
                }
                else {
                    v29 = ((uint64_t)(v25) >= (uint64_t)(UINT64_C(1048576)));
                    v28 = v29;
                }
                if (v28) {
                    v10 = UINT64_C(5);
                }
                else {
                    v30 = !(((v4) == (UINT64_C(0))));
                    if (v30) {
                        v31 = mk_i_narrow((uint64_t)(UINT64_C(268435455)) - (uint64_t)(v22), 64);
                    }
                    else {
                        v31 = v22;
                    }
                    v32 = v31;
                    v33 = mk_i_udivrem(v12, UINT64_C(68719476736), 0);
                    v34 = ((uint64_t)(v32) < (uint64_t)(v33));
                    if (v34) {
                        v35 = mk_i_udivrem(v12, UINT64_C(65536), 1);
                        v36 = mk_fn11(v32, v25, v35);
                        (void)mk_fn9(&((*v0)), v36);
                        v38 = v9;
                        v39 = mk_i_narrow((uint64_t)(v7), 32);
                        v40 = mk_i_narrow((uint64_t)(v39) * (uint64_t)(UINT64_C(65536)), 32);
                        v41 = mk_i_narrow((uint64_t)(v35), 32);
                        v42 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(v41), 32);
                        (*v2).data[v38] = v42;
                        v44 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
                        v9 = v44;
                        v45 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(v22), 64);
                        v5 = v45;
                        v46 = ((UINT64_C(0)) < ((*v0)).len ? (UINT64_C(0)) : (UINT64_C(0)) % (((*v0)).len + (((*v0)).len == 0)));
                        v47 = (*v0).data[v46];
                        v12 = v47;
                    }
                    else {
                        v48 = ((v4) == (UINT64_C(0)));
                        if (v48) {
                            v49 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(v22), 64);
                            v5 = v49;
                        }
                    }
                    v50 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(1)), 64);
                    v7 = v50;
                }
            }
        }
    }
    else {
        for (;;) {
            v13 = ((*v1)).len;
            v14 = ((uint64_t)(v7) < (uint64_t)(v13));
            if (v14) {
                v16 = ((v10) == (UINT64_C(0)));
                v15 = v16;
            }
            else {
                v15 = 0;
            }
            if (v15) {
                v18 = mk_fn13(v12, v5, v4);
                v19 = !(v18);
                v17 = v19;
            }
            else {
                v17 = 0;
            }
            if (!(v17)) break;
            v20 = ((v7) < ((*v1)).len ? (v7) : (v7) % (((*v1)).len + (((*v1)).len == 0)));
            v21 = (*v1).data[v20];
            v22 = mk_i_udivrem(v21, UINT64_C(4294967296), 0);
            v23 = ((v7) < ((*v1)).len ? (v7) : (v7) % (((*v1)).len + (((*v1)).len == 0)));
            v24 = (*v1).data[v23];
            v25 = mk_i_udivrem(v24, UINT64_C(4294967296), 1);
            v26 = ((uint64_t)(v22) > (uint64_t)(v5));
            if (v26) {
                v10 = UINT64_C(3);
            }
            else {
                v27 = ((uint64_t)(v22) >= (uint64_t)(UINT64_C(268435456)));
                if (v27) {
                    v28 = 1;
                }
                else {
                    v29 = ((uint64_t)(v25) >= (uint64_t)(UINT64_C(1048576)));
                    v28 = v29;
                }
                if (v28) {
                    v10 = UINT64_C(5);
                }
                else {
                    v30 = !(((v4) == (UINT64_C(0))));
                    if (v30) {
                        v31 = mk_i_narrow((uint64_t)(UINT64_C(268435455)) - (uint64_t)(v22), 64);
                    }
                    else {
                        v31 = v22;
                    }
                    v32 = v31;
                    v33 = mk_i_udivrem(v12, UINT64_C(68719476736), 0);
                    v34 = ((uint64_t)(v32) < (uint64_t)(v33));
                    if (v34) {
                        v35 = mk_i_udivrem(v12, UINT64_C(65536), 1);
                        v36 = mk_fn11(v32, v25, v35);
                        (void)mk_fn9(&((*v0)), v36);
                        v38 = ((v9) < ((*v2)).len ? (v9) : (v9) % (((*v2)).len + (((*v2)).len == 0)));
                        v39 = mk_i_narrow((uint64_t)(v7), 32);
                        v40 = mk_i_narrow((uint64_t)(v39) * (uint64_t)(UINT64_C(65536)), 32);
                        v41 = mk_i_narrow((uint64_t)(v35), 32);
                        v42 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(v41), 32);
                        (*v2).data[v38] = v42;
                        v44 = mk_i_narrow((uint64_t)(v9) + (uint64_t)(UINT64_C(1)), 64);
                        v9 = v44;
                        v45 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(v22), 64);
                        v5 = v45;
                        v46 = ((UINT64_C(0)) < ((*v0)).len ? (UINT64_C(0)) : (UINT64_C(0)) % (((*v0)).len + (((*v0)).len == 0)));
                        v47 = (*v0).data[v46];
                        v12 = v47;
                    }
                    else {
                        v48 = ((v4) == (UINT64_C(0)));
                        if (v48) {
                            v49 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(v22), 64);
                            v5 = v49;
                        }
                    }
                    v50 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(1)), 64);
                    v7 = v50;
                }
            }
        }
    }
    v51 = ((v10) == (UINT64_C(0)));
    if (v51) {
        v53 = mk_fn13(v12, v5, v4);
        v52 = v53;
    }
    else {
        v52 = 0;
    }
    if (v52) {
        v10 = UINT64_C(1);
    }
    (*v3).f3 = v5;
    v54 = mk_i_narrow((uint64_t)(v7), 64);
    (*v3).f4 = v54;
    v55 = mk_i_narrow((uint64_t)(v9), 64);
    (*v3).f5 = v55;
    return v10;
}
static uint64_t mk_fn15(mk_slice_uint64_t *v0, uint64_t v1) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v3, v4, v5, v6, v7, v9, v10, v11, v12, v13, v15, v16, v17, v18, v19;
    MK_UNUSED_LOCAL uint64_t v21, v22, v29, v30, v31, v33, v34, v35, v37, v38, v39, v40, v41, v42;
    MK_UNUSED_LOCAL uint8_t v8, v14, v20, v25, v26, v27, v28, v32, v36;
    v2 = v1;
    v3 = mk_i_narrow((uint64_t)(UINT64_C(2)) * (uint64_t)(v1), 64);
    v4 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
    v5 = UINT64_C(0);
    for (;;) {
        v6 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v7 = ((*v0)).len;
        v8 = ((uint64_t)(v6) < (uint64_t)(v7));
        if (!(v8)) break;
        v9 = ((v4) < ((*v0)).len ? (v4) : (v4) % (((*v0)).len + (((*v0)).len == 0)));
        v10 = (*v0).data[v9];
        v11 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        v12 = ((v11) < ((*v0)).len ? (v11) : (v11) % (((*v0)).len + (((*v0)).len == 0)));
        v13 = (*v0).data[v12];
        v14 = ((uint64_t)(v10) < (uint64_t)(v13));
        if (v14) {
            v15 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(1)), 64);
        }
        else {
            v15 = v4;
        }
        v2 = v15;
        v16 = mk_i_narrow((uint64_t)(UINT64_C(2)) * (uint64_t)(v2), 64);
        v17 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(1)), 64);
        v4 = v17;
        v18 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);
        v5 = v18;
    }
    v19 = ((*v0)).len;
    v20 = ((uint64_t)(v4) < (uint64_t)(v19));
    if (v20) {
        v2 = v4;
    }
    v21 = ((v1) < ((*v0)).len ? (v1) : (v1) % (((*v0)).len + (((*v0)).len == 0)));
    v22 = (*v0).data[v21];
    v25 = 0;
    for (;;) {
        v26 = ((uint64_t)(v2) > (uint64_t)(v1));
        if (v26) {
            v28 = !(v25);
            v27 = v28;
        }
        else {
            v27 = 0;
        }
        if (!(v27)) break;
        v29 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(1)), 64);
        v5 = v29;
        v30 = ((v2) < ((*v0)).len ? (v2) : (v2) % (((*v0)).len + (((*v0)).len == 0)));
        v31 = (*v0).data[v30];
        v32 = ((uint64_t)(v22) < (uint64_t)(v31));
        if (v32) {
            v25 = 1;
        }
        else {
            v33 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
            v34 = mk_i_udivrem(v33, UINT64_C(2), 0);
            v2 = v34;
        }
    }
    v35 = v22;
    for (;;) {
        v36 = ((uint64_t)(v2) > (uint64_t)(v1));
        if (!(v36)) break;
        v37 = ((v2) < ((*v0)).len ? (v2) : (v2) % (((*v0)).len + (((*v0)).len == 0)));
        v38 = (*v0).data[v37];
        v39 = ((v2) < ((*v0)).len ? (v2) : (v2) % (((*v0)).len + (((*v0)).len == 0)));
        (*v0).data[v39] = v35;
        v35 = v38;
        v40 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
        v41 = mk_i_udivrem(v40, UINT64_C(2), 0);
        v2 = v41;
    }
    v42 = ((v1) < ((*v0)).len ? (v1) : (v1) % (((*v0)).len + (((*v0)).len == 0)));
    (*v0).data[v42] = v35;
    return v5;
}
static uint64_t mk_fn16(mk_slice_uint64_t *v0, mk_s1 *restrict v1, uint64_t v2) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v6, v7, v12, v13, v14, v15, v16, v17, v18;
    MK_UNUSED_LOCAL uint8_t v8, v9, v10;
    v3 = (*v1).f1;
    v4 = mk_i_narrow((uint64_t)(v3), 64);
    v5 = (*v1).f0;
    v6 = mk_i_narrow((uint64_t)(v5), 64);
    v7 = UINT64_C(0);
    for (;;) {
        v8 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(0)));
        if (v8) {
            v10 = ((uint64_t)(v7) < (uint64_t)(v2));
            v9 = v10;
        }
        else {
            v9 = 0;
        }
        if (!(v9)) break;
        v12 = mk_i_narrow((uint64_t)(v6) - (uint64_t)(UINT64_C(1)), 64);
        v6 = v12;
        v14 = (v4) <= ((*v0)).len ? (v4) : ((*v0)).len;
        v13 = (UINT64_C(0)) <= v14 ? (UINT64_C(0)) : v14;
        v15 = mk_fn15(&(((mk_slice_uint64_t){ .data = (((*v0)).data) + (v13), .len = (v14) - (v13) })), v6);
        v16 = v15;
        v17 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(v16), 64);
        v7 = v17;
    }
    v18 = mk_i_narrow((uint64_t)(v6), 64);
    (*v1).f0 = v18;
    return v7;
}
static uint64_t mk_fn17(mk_slice_uint64_t *v0, mk_s1 *restrict v1, uint64_t v2) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v4, v5, v6, v7, v14, v15, v16, v17, v18, v19, v20, v22, v23, v24, v25;
    MK_UNUSED_LOCAL uint64_t v26, v27, v28;
    MK_UNUSED_LOCAL uint8_t v8, v9, v10, v11, v12;
    v3 = (*v1).f2;
    v4 = (*v1).f1;
    v5 = mk_i_narrow((uint64_t)(v4), 64);
    v6 = UINT64_C(0);
    for (;;) {
        v7 = mk_i_narrow((uint64_t)(v5), 64);
        v8 = ((uint64_t)(v7) > (uint64_t)(v3));
        if (v8) {
            v10 = ((uint64_t)(v5) > (uint64_t)(UINT64_C(1)));
            v9 = v10;
        }
        else {
            v9 = 0;
        }
        if (v9) {
            v12 = ((uint64_t)(v6) < (uint64_t)(v2));
            v11 = v12;
        }
        else {
            v11 = 0;
        }
        if (!(v11)) break;
        v14 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(UINT64_C(1)), 64);
        v5 = v14;
        v15 = ((UINT64_C(0)) < ((*v0)).len ? (UINT64_C(0)) : (UINT64_C(0)) % (((*v0)).len + (((*v0)).len == 0)));
        v16 = (*v0).data[v15];
        v17 = ((UINT64_C(0)) < ((*v0)).len ? (UINT64_C(0)) : (UINT64_C(0)) % (((*v0)).len + (((*v0)).len == 0)));
        v18 = ((v5) < ((*v0)).len ? (v5) : (v5) % (((*v0)).len + (((*v0)).len == 0)));
        v19 = (*v0).data[v18];
        (*v0).data[v17] = v19;
        v20 = ((v5) < ((*v0)).len ? (v5) : (v5) % (((*v0)).len + (((*v0)).len == 0)));
        (*v0).data[v20] = v16;
        v23 = (v5) <= ((*v0)).len ? (v5) : ((*v0)).len;
        v22 = (UINT64_C(0)) <= v23 ? (UINT64_C(0)) : v23;
        v24 = mk_fn15(&(((mk_slice_uint64_t){ .data = (((*v0)).data) + (v22), .len = (v23) - (v22) })), UINT64_C(0));
        v25 = v24;
        v26 = mk_i_narrow((uint64_t)(v6) + (uint64_t)(UINT64_C(1)), 64);
        v27 = mk_i_narrow((uint64_t)(v26) + (uint64_t)(v25), 64);
        v6 = v27;
    }
    v28 = mk_i_narrow((uint64_t)(v5), 64);
    (*v1).f1 = v28;
    return v6;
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
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_4topk_offer(mk_slice_uint64_t *v0, const mk_slice_uint64_t *v1, mk_slice_uint32_t *v2, mk_s0 *v3) {
    return mk_fn6(v0, (mk_slice_uint64_t *)v1, v2, v3);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_4topk_drain(mk_slice_uint64_t *v0, mk_s1 *v1, uint64_t v2) {
    return mk_fn7(v0, v1, v2);
}
