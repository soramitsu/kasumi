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

static void mk_bulk_backcopy64_chunk(void *out, const void *in, size_t first, size_t count, const uint64_t *args) {
    (void)args; __builtin_memcpy((uint64_t *)out + first, (const uint64_t *)in + first, count * sizeof(uint64_t));
}
static inline int mk_bulk_backcopy64(uint64_t *out, const uint64_t *in, size_t count, const uint64_t *args) {
    if (count > SIZE_MAX / sizeof(uint64_t)) return 0;
    uintptr_t d = (uintptr_t)out;
    uintptr_t s = (uintptr_t)in;
    if (d == s) return 1;
    if ((d > s ? d - s : s - d) < count * sizeof(uint64_t)) {
        if (d < s) return 0;
        __builtin_memmove(out, in, count * sizeof(uint64_t));
        return 1;
    }
    mk_bulk_backcopy64_chunk(out, in, 0, count, args);
    return 1;
}
static void mk_bulk_fill64_chunk(void *out, const void *in, size_t first, size_t count, const uint64_t *args) {
    (void)in; uint64_t *dst = (uint64_t *)out + first; uint64_t value = (uint64_t)args[0];
    if (count >= 512 / sizeof(*dst) && value == (UINT64_MAX / UINT8_MAX) * (uint8_t)value) {
        __builtin_memset(dst, (uint8_t)value, count * sizeof(*dst));
        return;
    }
    for (size_t i = 0; i < count; i++) dst[i] = value;
}
static inline int mk_bulk_fill64(uint64_t *out, const uint64_t *in, size_t count, const uint64_t *args) {
    if (count > SIZE_MAX / sizeof(uint64_t)) return 0;
    mk_bulk_fill64_chunk(out, in, 0, count, args);
    return 1;
}
static void mk_bulk_copy64_chunk(void *out, const void *in, size_t first, size_t count, const uint64_t *args) {
    (void)args; __builtin_memcpy((uint64_t *)out + first, (const uint64_t *)in + first, count * sizeof(uint64_t));
}
static inline int mk_bulk_copy64(uint64_t *out, const uint64_t *in, size_t count, const uint64_t *args) {
    if (count > SIZE_MAX / sizeof(uint64_t)) return 0;
    uintptr_t d = (uintptr_t)out;
    uintptr_t s = (uintptr_t)in;
    if (d == s) return 1;
    if ((d > s ? d - s : s - d) < count * sizeof(uint64_t)) {
        if (d > s) return 0;
        __builtin_memmove(out, in, count * sizeof(uint64_t));
        return 1;
    }
    mk_bulk_copy64_chunk(out, in, 0, count, args);
    return 1;
}
static void mk_bulk_copy8_chunk(void *out, const void *in, size_t first, size_t count, const uint64_t *args) {
    (void)args; __builtin_memcpy((uint8_t *)out + first, (const uint8_t *)in + first, count * sizeof(uint8_t));
}
static inline int mk_bulk_copy8(uint8_t *out, const uint8_t *in, size_t count, const uint64_t *args) {
    if (count > SIZE_MAX / sizeof(uint8_t)) return 0;
    uintptr_t d = (uintptr_t)out;
    uintptr_t s = (uintptr_t)in;
    if (d == s) return 1;
    if ((d > s ? d - s : s - d) < count * sizeof(uint8_t)) {
        if (d > s) return 0;
        __builtin_memmove(out, in, count * sizeof(uint8_t));
        return 1;
    }
    mk_bulk_copy8_chunk(out, in, 0, count, args);
    return 1;
}

typedef struct { uint8_t sentinel; } mk_unit;
_Static_assert(sizeof(mk_unit) == 1, "mk_unit layout");
typedef struct { uint64_t data[8]; } mk_a8_uint64_t;
_Static_assert(offsetof(mk_a8_uint64_t, data) == 0 && sizeof(mk_a8_uint64_t) == 8 * sizeof(uint64_t), "mk_a8_uint64_t layout");
typedef struct { uint64_t *data; uint64_t len; } mk_slice_uint64_t;
_Static_assert(offsetof(mk_slice_uint64_t, data) == 0 && offsetof(mk_slice_uint64_t, len) == 8 && sizeof(mk_slice_uint64_t) == 16, "mk_slice_uint64_t layout");
typedef struct { uint8_t data[8]; } mk_a8_uint8_t;
_Static_assert(offsetof(mk_a8_uint8_t, data) == 0 && sizeof(mk_a8_uint8_t) == 8 * sizeof(uint8_t), "mk_a8_uint8_t layout");
typedef struct { uint64_t data[9]; } mk_a9_uint64_t;
_Static_assert(offsetof(mk_a9_uint64_t, data) == 0 && sizeof(mk_a9_uint64_t) == 9 * sizeof(uint64_t), "mk_a9_uint64_t layout");
typedef struct { uint64_t data[64]; } mk_a64_uint64_t;
_Static_assert(offsetof(mk_a64_uint64_t, data) == 0 && sizeof(mk_a64_uint64_t) == 64 * sizeof(uint64_t), "mk_a64_uint64_t layout");
typedef struct { mk_a9_uint64_t *data; uint64_t len; } mk_slice_mk_a9_uint64_t;
_Static_assert(offsetof(mk_slice_mk_a9_uint64_t, data) == 0 && offsetof(mk_slice_mk_a9_uint64_t, len) == 8 && sizeof(mk_slice_mk_a9_uint64_t) == 16, "mk_slice_mk_a9_uint64_t layout");

static mk_unit mk_fn5(void);
static uint8_t mk_fn6(uint64_t v0, uint64_t v1, uint64_t v2);
static uint64_t mk_fn7(uint64_t v0, uint64_t v1);
static uint64_t mk_fn8(mk_a8_uint64_t *v0, uint64_t v1);
static uint8_t mk_fn9(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1);
static uint8_t mk_fn10(mk_slice_uint64_t *v0, uint64_t v1);
static uint8_t mk_fn11(mk_slice_uint64_t *v0, uint64_t v1);
static uint8_t mk_fn12(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, mk_a8_uint8_t *v2, uint64_t v3, uint64_t v4, uint64_t v5);
static uint8_t mk_fn13(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, mk_a8_uint8_t *v2, uint64_t v3, uint64_t v4);
static uint8_t mk_fn14(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, uint64_t v2, uint64_t v3, uint64_t v4);
static uint64_t mk_fn15(uint64_t v0);
static uint64_t mk_fn16(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5, uint64_t v6, uint64_t v7, uint64_t v8, uint64_t v9, uint64_t *v10, uint64_t *v11, uint64_t *v12, uint64_t *v13, uint64_t *v14, uint64_t *v15, uint64_t *v16, uint64_t *v17, uint64_t *v18);
static uint64_t mk_fn17(mk_a9_uint64_t *v0, mk_a8_uint8_t *v1, uint64_t v2, mk_a64_uint64_t *v3);
static uint64_t mk_fn18(mk_slice_mk_a9_uint64_t *v0, mk_a8_uint64_t *v1, uint64_t v2, mk_a64_uint64_t *v3, uint64_t *v4);
static uint64_t mk_fn19(uint64_t v0);
static mk_unit mk_fn20(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1, uint64_t v2);
static mk_unit mk_fn21(mk_a8_uint8_t *v0, uint8_t v1, uint64_t v2);
static mk_unit mk_fn22(mk_a8_uint8_t *v0, uint8_t v1);
static uint64_t mk_fn23(uint64_t v0, uint64_t v1);
static uint64_t mk_fn24(uint64_t v0);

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
static uint8_t mk_fn6(uint64_t v0, uint64_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v7, v8, v10, v11;
    MK_UNUSED_LOCAL uint8_t v3, v4, v5, v6, v9, v12;
    v3 = ((uint64_t)(v1) >= (uint64_t)(UINT64_C(128)));
    if (v3) {
        v5 = ((uint64_t)(v0) < (uint64_t)(UINT64_C(128)));
        if (v5) {
            v6 = 1;
        }
        else {
            v7 = mk_i_udivrem(v1, UINT64_C(4), 0);
            v8 = mk_i_udivrem(v1, UINT64_C(4), 1);
            v9 = ((v8) == (UINT64_C(0)));
            if (v9) {
                v10 = UINT64_C(0);
            }
            else {
                v10 = UINT64_C(1);
            }
            v11 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(v10), 64);
            v12 = ((uint64_t)(v2) >= (uint64_t)(v11));
            v6 = v12;
        }
        v4 = v6;
    }
    else {
        v4 = 0;
    }
    return v4;
}
static uint64_t mk_fn7(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint8_t v2;
    (void)&v2;
    uint64_t v3;
    (void)&v3;
    uint32_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint64_t v6;
    (void)&v6;
    v2 = ((uint64_t)(v1) >= (uint64_t)(UINT64_C(64)));
    if (v2) {
        v3 = mk_i_narrow((uint64_t)(v0) ^ (uint64_t)(UINT64_C(18446744073709551615)), 64);
    }
    else {
        v4 = mk_i_narrow((uint64_t)(v1), 32);
        v5 = mk_i_narrow((uint64_t)(UINT64_C(1)) << ((uint64_t)(v4) & 63U), 64);
        v6 = mk_i_narrow((uint64_t)(v5) - (uint64_t)(UINT64_C(1)), 64);
        v3 = mk_i_narrow((uint64_t)(v0) ^ (uint64_t)(v6), 64);
    }
    return v3;
}
static uint64_t mk_fn8(mk_a8_uint64_t *v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v3, v5, v6, v7, v9;
    MK_UNUSED_LOCAL uint8_t v2, v4, v8;
    v2 = ((uint64_t)(v1) < (uint64_t)(UINT64_C(8)));
    if (v2) {
        return v1;
    }
    v3 = UINT64_C(0);
    for (;;) {
        v4 = ((uint64_t)(v3) < (uint64_t)(UINT64_C(8)));
        if (!(v4)) break;
        v5 = mk_i_narrow((uint64_t)(v3), 64);
        v6 = (v5) % UINT64_C(8);
        v7 = (*v0).data[v6];
        v8 = ((v7) == (UINT64_C(0)));
        if (v8) {
            return v3;
        }
        v9 = mk_i_narrow((uint64_t)(v3) + (uint64_t)(UINT64_C(1)), 64);
        v3 = v9;
    }
    return UINT64_C(8);
}
static uint8_t mk_fn9(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint64_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v5, v6, v8, v9, v10, v11, v13, v16;
    MK_UNUSED_LOCAL uint8_t v3, v4, v7, v12, v14;
    v2 = (*v0).len;
    v3 = ((uint64_t)(v2) > (uint64_t)(UINT64_C(512)));
    if (v3) {
        v4 = 1;
    }
    else {
        v5 = (*v0).len;
        v6 = mk_i_udivrem(v5, UINT64_C(8), 1);
        v7 = !(((v6) == (UINT64_C(0))));
        v4 = v7;
    }
    if (v4) {
        return 0;
    }
    v8 = (*v0).len;
    v9 = mk_i_udivrem(v8, UINT64_C(8), 0);
    v10 = (*v1).len;
    v11 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v9), 64);
    v12 = !(((v10) == (v11)));
    if (v12) {
        return 0;
    }
    v13 = UINT64_C(0);
    for (;;) {
        v14 = ((uint64_t)(v13) < (uint64_t)(v9));
        if (!(v14)) break;
        (void)mk_fn20(&((*v0)), &((*v1)), v13);
        v16 = mk_i_narrow((uint64_t)(v13) + (uint64_t)(UINT64_C(1)), 64);
        v13 = v16;
    }
    return 1;
}
static uint8_t mk_fn10(mk_slice_uint64_t *v0, uint64_t v1) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint32_t v12, v13;
    MK_UNUSED_LOCAL uint64_t v4, v7, v8, v9, v10, v14, v15, v16, v18, v19, v20, v21, v22, v23, v25, v26;
    MK_UNUSED_LOCAL uint64_t v27;
    MK_UNUSED_LOCAL uint8_t v2, v3, v5, v6, v11, v17, v24;
    v2 = ((uint64_t)(v1) > (uint64_t)(UINT64_C(63)));
    if (v2) {
        v3 = 1;
    }
    else {
        v4 = (*v0).len;
        v5 = ((uint64_t)(v4) > (uint64_t)(UINT64_C(576)));
        v3 = v5;
    }
    if (v3) {
        v6 = 1;
    }
    else {
        v7 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v1), 64);
        v8 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(9)), 64);
        v9 = (*v0).len;
        v10 = mk_i_narrow((uint64_t)(v9), 64);
        v11 = ((uint64_t)(v8) > (uint64_t)(v10));
        v6 = v11;
    }
    if (v6) {
        return 0;
    }
    v12 = mk_i_narrow((uint64_t)(v1), 32);
    v13 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v12), 32);
    v14 = mk_i_narrow((uint64_t)(v13), 64);
    v15 = (*v0).len;
    v16 = mk_i_narrow((uint64_t)(v15) - (uint64_t)(UINT64_C(9)), 64);
    if (v14 < v16 && UINT64_C(9) <= (*v0).len && v16 <= (*v0).len - UINT64_C(9) && v16 <= (*v0).len && mk_bulk_backcopy64(((*v0).data + (UINT64_C(9) + v14)), ((*v0).data + v14), v16 - v14, NULL)) v16 = v14;
    for (;;) {
        v17 = ((uint64_t)(v16) > (uint64_t)(v14));
        if (!(v17)) break;
        v18 = mk_i_narrow((uint64_t)(v16) - (uint64_t)(UINT64_C(1)), 64);
        v16 = v18;
        v19 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(9)), 64);
        v20 = ((v19) < (*v0).len ? (v19) : (v19) % ((*v0).len + ((*v0).len == 0)));
        v21 = ((v16) < (*v0).len ? (v16) : (v16) % ((*v0).len + ((*v0).len == 0)));
        v22 = (*v0).data[v21];
        (*v0).data[v20] = v22;
    }
    v23 = UINT64_C(0);
    if (v23 < UINT64_C(9) && v14 <= (*v0).len && UINT64_C(9) <= (*v0).len - v14 && mk_bulk_fill64(((*v0).data + (v14 + v23)), NULL, UINT64_C(9) - v23, (const uint64_t[]){UINT64_C(0)})) v23 = UINT64_C(9);
    for (;;) {
        v24 = ((uint64_t)(v23) < (uint64_t)(UINT64_C(9)));
        if (!(v24)) break;
        v25 = mk_i_narrow((uint64_t)(v14) + (uint64_t)(v23), 64);
        v26 = ((v25) < (*v0).len ? (v25) : (v25) % ((*v0).len + ((*v0).len == 0)));
        (*v0).data[v26] = UINT64_C(0);
        v27 = mk_i_narrow((uint64_t)(v23) + (uint64_t)(UINT64_C(1)), 64);
        v23 = v27;
    }
    return 1;
}
static uint8_t mk_fn11(mk_slice_uint64_t *v0, uint64_t v1) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v4, v5, v6, v7, v9, v10, v11, v12, v14, v15, v16, v17, v18;
    MK_UNUSED_LOCAL uint8_t v2, v3, v8, v13;
    v2 = ((uint64_t)(v1) >= (uint64_t)(UINT64_C(64)));
    if (v2) {
        v3 = 1;
    }
    else {
        v4 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v1), 64);
        v5 = mk_i_narrow((uint64_t)(v4) + (uint64_t)(UINT64_C(9)), 64);
        v6 = (*v0).len;
        v7 = mk_i_narrow((uint64_t)(v6), 64);
        v8 = ((uint64_t)(v5) > (uint64_t)(v7));
        v3 = v8;
    }
    if (v3) {
        return 0;
    }
    v9 = mk_i_narrow((uint64_t)(v1), 64);
    v10 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v9), 64);
    v11 = (*v0).len;
    v12 = mk_i_narrow((uint64_t)(v11) - (uint64_t)(UINT64_C(9)), 64);
    if (v10 < v12 && v12 <= (*v0).len && UINT64_C(9) <= (*v0).len && v12 <= (*v0).len - UINT64_C(9) && mk_bulk_copy64(((*v0).data + v10), ((*v0).data + (UINT64_C(9) + v10)), v12 - v10, NULL)) v10 = v12;
    for (;;) {
        v13 = ((uint64_t)(v10) < (uint64_t)(v12));
        if (!(v13)) break;
        v14 = ((v10) < (*v0).len ? (v10) : (v10) % ((*v0).len + ((*v0).len == 0)));
        v15 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(9)), 64);
        v16 = ((v15) < (*v0).len ? (v15) : (v15) % ((*v0).len + ((*v0).len == 0)));
        v17 = (*v0).data[v16];
        (*v0).data[v14] = v17;
        v18 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 64);
        v10 = v18;
    }
    return 1;
}
static uint8_t mk_fn12(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, mk_a8_uint8_t *v2, uint64_t v3, uint64_t v4, uint64_t v5) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    MK_UNUSED_LOCAL uint64_t v8, v9, v10, v11, v15, v16, v17, v18, v19, v28, v29, v30, v31, v32, v33, v34;
    MK_UNUSED_LOCAL uint64_t v35, v36, v37, v38, v39, v40, v41, v42;
    MK_UNUSED_LOCAL uint8_t v6, v7, v12, v13, v14, v20, v21, v22, v23, v25, v26, v27;
    v6 = ((uint64_t)(v3) >= (uint64_t)(UINT64_C(64)));
    if (v6) {
        v7 = 1;
    }
    else {
        v8 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v3), 64);
        v9 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(UINT64_C(9)), 64);
        v10 = (*v0).len;
        v11 = mk_i_narrow((uint64_t)(v10), 64);
        v12 = ((uint64_t)(v9) > (uint64_t)(v11));
        v7 = v12;
    }
    if (v7) {
        v13 = 1;
    }
    else {
        v14 = ((uint64_t)(v4) >= (uint64_t)(UINT64_C(8)));
        v13 = v14;
    }
    if (v13) {
        return UINT64_C(0);
    }
    v15 = mk_i_narrow((uint64_t)(v3), 64);
    v16 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v15), 64);
    v17 = mk_i_narrow((uint64_t)(v4), 64);
    v18 = (v17) % UINT64_C(8);
    v19 = (*v1).data[v18];
    v20 = UINT64_C(1);
    v21 = ((v19) == (UINT64_C(0)));
    if (v21) {
        v22 = ((uint64_t)(v5) >= (uint64_t)(UINT64_C(8)));
        if (v22) {
            v23 = 1;
        }
        else {
            v25 = (*v2).data[7];
            v26 = !(((v25) == (UINT64_C(8))));
            v23 = v26;
        }
        if (v23) {
            return UINT64_C(0);
        }
        v27 = mk_i_narrow((uint64_t)(v4), 8);
        v28 = mk_i_narrow((uint64_t)(v5), 64);
        (void)mk_fn21(&((*v2)), v27, v28);
        v20 = UINT64_C(3);
    }
    v29 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(v17), 64);
    v30 = ((v29) < (*v0).len ? (v29) : (v29) % ((*v0).len + ((*v0).len == 0)));
    v31 = (*v0).data[v30];
    v32 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(8)), 64);
    v33 = ((v32) < (*v0).len ? (v32) : (v32) % ((*v0).len + ((*v0).len == 0)));
    v34 = (*v0).data[v33];
    v35 = (v17) % UINT64_C(8);
    v36 = mk_i_narrow((uint64_t)(v19) + (uint64_t)(UINT64_C(1)), 64);
    (*v1).data[v35] = v36;
    v37 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(v17), 64);
    v38 = ((v37) < (*v0).len ? (v37) : (v37) % ((*v0).len + ((*v0).len == 0)));
    v39 = mk_i_narrow((uint64_t)(v31) + (uint64_t)(UINT64_C(1)), 64);
    (*v0).data[v38] = v39;
    v40 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(8)), 64);
    v41 = ((v40) < (*v0).len ? (v40) : (v40) % ((*v0).len + ((*v0).len == 0)));
    v42 = mk_i_narrow((uint64_t)(v34) + (uint64_t)(UINT64_C(1)), 64);
    (*v0).data[v41] = v42;
    return v20;
}
static uint8_t mk_fn13(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, mk_a8_uint8_t *v2, uint64_t v3, uint64_t v4) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint64_t v7, v8, v9, v10, v14, v15, v16, v17, v18, v19, v20, v21, v22, v23, v24, v30;
    MK_UNUSED_LOCAL uint64_t v31, v32, v33, v34, v35, v36, v37;
    MK_UNUSED_LOCAL uint8_t v5, v6, v11, v12, v13, v25, v26, v27, v28, v29, v38, v39, v40, v41, v42, v43;
    v5 = ((uint64_t)(v3) >= (uint64_t)(UINT64_C(64)));
    if (v5) {
        v6 = 1;
    }
    else {
        v7 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v3), 64);
        v8 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(9)), 64);
        v9 = (*v0).len;
        v10 = mk_i_narrow((uint64_t)(v9), 64);
        v11 = ((uint64_t)(v8) > (uint64_t)(v10));
        v6 = v11;
    }
    if (v6) {
        v12 = 1;
    }
    else {
        v13 = ((uint64_t)(v4) >= (uint64_t)(UINT64_C(8)));
        v12 = v13;
    }
    if (v12) {
        return UINT64_C(0);
    }
    v14 = mk_i_narrow((uint64_t)(v3), 64);
    v15 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v14), 64);
    v16 = mk_i_narrow((uint64_t)(v4), 64);
    v17 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v16), 64);
    v18 = ((v17) < (*v0).len ? (v17) : (v17) % ((*v0).len + ((*v0).len == 0)));
    v19 = (*v0).data[v18];
    v20 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(UINT64_C(8)), 64);
    v21 = ((v20) < (*v0).len ? (v20) : (v20) % ((*v0).len + ((*v0).len == 0)));
    v22 = (*v0).data[v21];
    v23 = (v16) % UINT64_C(8);
    v24 = (*v1).data[v23];
    v25 = ((v19) == (UINT64_C(0)));
    if (v25) {
        v26 = 1;
    }
    else {
        v27 = ((v22) == (UINT64_C(0)));
        v26 = v27;
    }
    if (v26) {
        v28 = 1;
    }
    else {
        v29 = ((v24) == (UINT64_C(0)));
        v28 = v29;
    }
    if (v28) {
        return UINT64_C(0);
    }
    v30 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v16), 64);
    v31 = ((v30) < (*v0).len ? (v30) : (v30) % ((*v0).len + ((*v0).len == 0)));
    v32 = mk_i_narrow((uint64_t)(v19) - (uint64_t)(UINT64_C(1)), 64);
    (*v0).data[v31] = v32;
    v33 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(UINT64_C(8)), 64);
    v34 = ((v33) < (*v0).len ? (v33) : (v33) % ((*v0).len + ((*v0).len == 0)));
    v35 = mk_i_narrow((uint64_t)(v22) - (uint64_t)(UINT64_C(1)), 64);
    (*v0).data[v34] = v35;
    v36 = (v16) % UINT64_C(8);
    v37 = mk_i_narrow((uint64_t)(v24) - (uint64_t)(UINT64_C(1)), 64);
    (*v1).data[v36] = v37;
    v38 = ((v22) == (UINT64_C(1)));
    if (v38) {
        v39 = UINT64_C(5);
    }
    else {
        v39 = UINT64_C(1);
    }
    v40 = v39;
    v41 = ((v24) == (UINT64_C(1)));
    if (v41) {
        v42 = mk_i_narrow((uint64_t)(v4), 8);
        (void)mk_fn22(&((*v2)), v42);
        v43 = mk_i_narrow((uint64_t)(v40) + (uint64_t)(UINT64_C(2)), 8);
        v40 = v43;
    }
    return v40;
}
static uint8_t mk_fn14(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, uint64_t v2, uint64_t v3, uint64_t v4) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint64_t v7, v8, v9, v10, v14, v15, v16, v17, v18, v19, v20, v21, v27, v28, v29, v30;
    MK_UNUSED_LOCAL uint64_t v31, v32, v35, v36, v37, v38, v39, v40, v41, v42, v43, v44;
    MK_UNUSED_LOCAL uint8_t v5, v6, v11, v12, v13, v22, v23, v24, v25, v26, v33, v34;
    v5 = ((uint64_t)(v2) >= (uint64_t)(UINT64_C(64)));
    if (v5) {
        v6 = 1;
    }
    else {
        v7 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v2), 64);
        v8 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(9)), 64);
        v9 = (*v0).len;
        v10 = mk_i_narrow((uint64_t)(v9), 64);
        v11 = ((uint64_t)(v8) > (uint64_t)(v10));
        v6 = v11;
    }
    if (v6) {
        v12 = 1;
    }
    else {
        v13 = ((uint64_t)(v3) >= (uint64_t)(UINT64_C(8)));
        v12 = v13;
    }
    if (v12) {
        return 0;
    }
    v14 = mk_i_narrow((uint64_t)(v2), 64);
    v15 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v14), 64);
    v16 = mk_i_narrow((uint64_t)(v3), 64);
    v17 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v16), 64);
    v18 = ((v17) < (*v0).len ? (v17) : (v17) % ((*v0).len + ((*v0).len == 0)));
    v19 = (*v0).data[v18];
    v20 = (v16) % UINT64_C(8);
    v21 = (*v1).data[v20];
    v22 = ((v19) == (UINT64_C(0)));
    if (v22) {
        v23 = 1;
    }
    else {
        v24 = ((uint64_t)(v21) < (uint64_t)(UINT64_C(2)));
        v23 = v24;
    }
    if (v23) {
        v25 = 1;
    }
    else {
        v26 = ((uint64_t)(v4) >= (uint64_t)(UINT64_C(8)));
        v25 = v26;
    }
    if (v25) {
        return 0;
    }
    v27 = mk_i_narrow((uint64_t)(v4), 64);
    v28 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v27), 64);
    v29 = ((v28) < (*v0).len ? (v28) : (v28) % ((*v0).len + ((*v0).len == 0)));
    v30 = (*v0).data[v29];
    v31 = (v27) % UINT64_C(8);
    v32 = (*v1).data[v31];
    v33 = ((v32) == (UINT64_C(0)));
    if (v33) {
        return 0;
    }
    v34 = ((v16) == (v27));
    if (v34) {
        return 1;
    }
    v35 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v16), 64);
    v36 = ((v35) < (*v0).len ? (v35) : (v35) % ((*v0).len + ((*v0).len == 0)));
    v37 = mk_i_narrow((uint64_t)(v19) - (uint64_t)(UINT64_C(1)), 64);
    (*v0).data[v36] = v37;
    v38 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(v27), 64);
    v39 = ((v38) < (*v0).len ? (v38) : (v38) % ((*v0).len + ((*v0).len == 0)));
    v40 = mk_i_narrow((uint64_t)(v30) + (uint64_t)(UINT64_C(1)), 64);
    (*v0).data[v39] = v40;
    v41 = (v16) % UINT64_C(8);
    v42 = mk_i_narrow((uint64_t)(v21) - (uint64_t)(UINT64_C(1)), 64);
    (*v1).data[v41] = v42;
    v43 = (v27) % UINT64_C(8);
    v44 = mk_i_narrow((uint64_t)(v32) + (uint64_t)(UINT64_C(1)), 64);
    (*v1).data[v43] = v44;
    return 1;
}
static uint64_t mk_fn15(uint64_t v0) {
    (void)&v0;
    uint64_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    v2 = mk_fn19(v0);
    v3 = ((v2) == (UINT64_C(0)));
    if (v3) {
        v4 = UINT64_C(64);
    }
    else {
        v4 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
    }
    return v4;
}
static uint64_t mk_fn16(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5, uint64_t v6, uint64_t v7, uint64_t v8, uint64_t v9, uint64_t *v10, uint64_t *v11, uint64_t *v12, uint64_t *v13, uint64_t *v14, uint64_t *v15, uint64_t *v16, uint64_t *v17, uint64_t *v18) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    (void)&v5;
    (void)&v6;
    (void)&v7;
    (void)&v8;
    (void)&v9;
    (void)&v10;
    (void)&v11;
    (void)&v12;
    (void)&v13;
    (void)&v14;
    (void)&v15;
    (void)&v16;
    (void)&v17;
    (void)&v18;
    MK_UNUSED_LOCAL uint64_t v19, v20, v21, v22, v23, v24, v25, v26, v27, v28;
    v19 = mk_i_narrow((uint64_t)((*v10)) + (uint64_t)(v1), 64);
    (*v10) = v19;
    v20 = mk_i_narrow((uint64_t)((*v11)) + (uint64_t)(v2), 64);
    (*v11) = v20;
    v21 = mk_i_narrow((uint64_t)((*v12)) + (uint64_t)(v3), 64);
    (*v12) = v21;
    v22 = mk_i_narrow((uint64_t)((*v13)) + (uint64_t)(v4), 64);
    (*v13) = v22;
    v23 = mk_i_narrow((uint64_t)((*v14)) + (uint64_t)(v5), 64);
    (*v14) = v23;
    v24 = mk_i_narrow((uint64_t)((*v15)) + (uint64_t)(v6), 64);
    (*v15) = v24;
    v25 = mk_i_narrow((uint64_t)((*v16)) + (uint64_t)(v7), 64);
    (*v16) = v25;
    v26 = mk_i_narrow((uint64_t)((*v17)) + (uint64_t)(v8), 64);
    (*v17) = v26;
    v27 = mk_i_narrow((uint64_t)((*v18)) + (uint64_t)(v9), 64);
    (*v18) = v27;
    v28 = mk_fn24(v0);
    return v28;
}
static uint64_t mk_fn17(mk_a9_uint64_t *v0, mk_a8_uint8_t *v1, uint64_t v2, mk_a64_uint64_t *v3) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    MK_UNUSED_LOCAL uint64_t v5, v6, v7, v9, v11, v13, v14, v15, v16, v18;
    MK_UNUSED_LOCAL uint8_t v4, v8, v10, v12;
    v4 = ((uint64_t)(v2) < (uint64_t)(UINT64_C(8)));
    if (v4) {
        v5 = mk_i_narrow((uint64_t)(v2), 64);
    }
    else {
        v5 = UINT64_C(8);
    }
    v6 = v5;
    v7 = UINT64_C(0);
    for (;;) {
        v8 = ((uint64_t)(v7) < (uint64_t)(v6));
        if (!(v8)) break;
        v9 = (v7) % UINT64_C(8);
        v10 = (*v1).data[v9];
        v11 = mk_i_narrow((uint64_t)(v10), 64);
        v12 = ((uint64_t)(v11) < (uint64_t)(UINT64_C(8)));
        if (v12) {
            v13 = (v7) % UINT64_C(64);
            v14 = (v11) % UINT64_C(9);
            v15 = (*v0).data[v14];
            (*v3).data[v13] = v15;
        }
        v16 = mk_i_narrow((uint64_t)(v7) + (uint64_t)(UINT64_C(1)), 64);
        v7 = v16;
    }
    v18 = (*v0).data[8];
    return v18;
}
static uint64_t mk_fn18(mk_slice_mk_a9_uint64_t *v0, mk_a8_uint64_t *v1, uint64_t v2, mk_a64_uint64_t *v3, uint64_t *v4) {
    mk_slice_mk_a9_uint64_t view0 = *v0;
    v0 = &view0;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    (void)&v3;
    (void)&v4;
    MK_UNUSED_LOCAL uint32_t v30;
    MK_UNUSED_LOCAL uint64_t v6, v11, v13, v14, v15, v16, v19, v20, v21, v22, v23, v24, v25, v26, v27, v28;
    MK_UNUSED_LOCAL uint64_t v29, v31, v32;
    MK_UNUSED_LOCAL uint8_t v7, v8, v9, v10, v12, v17;
    v6 = mk_fn19(v2);
    v7 = ((v6) == (UINT64_C(0)));
    if (v7) {
        v8 = 1;
    }
    else {
        v9 = ((uint64_t)(v6) > (uint64_t)(UINT64_C(8)));
        v8 = v9;
    }
    if (v8) {
        v10 = 1;
    }
    else {
        v11 = (*v0).len;
        v12 = ((uint64_t)(v11) > (uint64_t)(UINT64_C(64)));
        v10 = v12;
    }
    if (v10) {
        return UINT64_C(0);
    }
    v13 = mk_i_narrow((uint64_t)(v6) - (uint64_t)(UINT64_C(1)), 64);
    v14 = mk_i_narrow((uint64_t)(v13), 64);
    v15 = UINT64_C(0);
    for (;;) {
        v16 = (*v0).len;
        v17 = ((uint64_t)(v15) < (uint64_t)(v16));
        if (!(v17)) break;
        v19 = (v15) % UINT64_C(64);
        v20 = (v15) % UINT64_C(64);
        v21 = (*v3).data[v20];
        v22 = v15;
        v23 = (v14) % UINT64_C(9);
        v24 = (*v0).data[v22].data[v23];
        v25 = mk_fn23(v21, v24);
        (*v3).data[v19] = v25;
        v26 = mk_i_narrow((uint64_t)(v15) + (uint64_t)(UINT64_C(1)), 64);
        v15 = v26;
    }
    v27 = (v14) % UINT64_C(8);
    v28 = (*v1).data[v27];
    v29 = mk_fn23((*v4), v28);
    (*v4) = v29;
    v30 = mk_i_narrow((uint64_t)(v14), 32);
    v31 = mk_i_narrow((uint64_t)(UINT64_C(1)) << ((uint64_t)(v30) & 63U), 64);
    v32 = mk_i_narrow((uint64_t)(v2) ^ (uint64_t)(v31), 64);
    return v32;
}
static uint64_t mk_fn19(uint64_t v0) {
    #if (defined(__GNUC__) || defined(__clang__)) && ULLONG_MAX == UINT64_MAX
    return v0 ? 64 - __builtin_clzll(v0) : 0;
    #else
    uint64_t count = 0;
    while (v0) { v0 >>= 1; ++count; }
    return count;
    #endif
}
static mk_unit mk_fn20(mk_slice_uint64_t *v0, mk_slice_uint64_t *v1, uint64_t v2) {
    mk_slice_uint64_t view0 = *v0;
    v0 = &view0;
    mk_slice_uint64_t view1 = *v1;
    v1 = &view1;
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint32_t v3, v4, v6, v7;
    MK_UNUSED_LOCAL uint64_t v5, v8, v9, v10, v13, v14, v16, v17, v19, v20, v21, v22, v23, v24, v25, v26;
    MK_UNUSED_LOCAL uint64_t v27;
    MK_UNUSED_LOCAL uint8_t v11, v12, v15, v18;
    v3 = mk_i_narrow((uint64_t)(v2), 32);
    v4 = mk_i_narrow((uint64_t)(UINT64_C(8)) * (uint64_t)(v3), 32);
    v5 = mk_i_narrow((uint64_t)(v4), 64);
    v6 = mk_i_narrow((uint64_t)(v2), 32);
    v7 = mk_i_narrow((uint64_t)(UINT64_C(9)) * (uint64_t)(v6), 32);
    v8 = mk_i_narrow((uint64_t)(v7), 64);
    v9 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(UINT64_C(8)), 64);
    v10 = (*v0).len;
    v11 = ((uint64_t)(v9) > (uint64_t)(v10));
    if (v11) {
        v12 = 1;
    }
    else {
        v13 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(UINT64_C(9)), 64);
        v14 = (*v1).len;
        v15 = ((uint64_t)(v13) > (uint64_t)(v14));
        v12 = v15;
    }
    if (v12) {
        return (mk_unit){0};
    }
    v16 = UINT64_C(0);
    v17 = UINT64_C(0);
    for (;;) {
        v18 = ((uint64_t)(v16) < (uint64_t)(UINT64_C(8)));
        if (!(v18)) break;
        v19 = mk_i_narrow((uint64_t)(v5) + (uint64_t)(v16), 64);
        v20 = ((v19) < (*v0).len ? (v19) : (v19) % ((*v0).len + ((*v0).len == 0)));
        v21 = (*v0).data[v20];
        v22 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(v16), 64);
        v23 = ((v22) < (*v1).len ? (v22) : (v22) % ((*v1).len + ((*v1).len == 0)));
        (*v1).data[v23] = v21;
        v24 = mk_i_narrow((uint64_t)(v17) + (uint64_t)(v21), 64);
        v17 = v24;
        v25 = mk_i_narrow((uint64_t)(v16) + (uint64_t)(UINT64_C(1)), 64);
        v16 = v25;
    }
    v26 = mk_i_narrow((uint64_t)(v8) + (uint64_t)(UINT64_C(8)), 64);
    v27 = ((v26) < (*v1).len ? (v26) : (v26) % ((*v1).len + ((*v1).len == 0)));
    (*v1).data[v27] = v17;
    return (mk_unit){0};
}
static mk_unit mk_fn21(mk_a8_uint8_t *v0, uint8_t v1, uint64_t v2) {
    (void)&v0;
    (void)&v1;
    (void)&v2;
    MK_UNUSED_LOCAL uint64_t v3, v5, v6, v7, v9, v10;
    MK_UNUSED_LOCAL uint8_t v4, v8;
    v3 = UINT64_C(7);
    for (;;) {
        v4 = ((uint64_t)(v3) > (uint64_t)(v2));
        if (!(v4)) break;
        v5 = (v3) % UINT64_C(8);
        v6 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
        v7 = (v6) % UINT64_C(8);
        v8 = (*v0).data[v7];
        (*v0).data[v5] = v8;
        v9 = mk_i_narrow((uint64_t)(v3) - (uint64_t)(UINT64_C(1)), 64);
        v3 = v9;
    }
    v10 = (v2) % UINT64_C(8);
    (*v0).data[v10] = v1;
    return (mk_unit){0};
}
static mk_unit mk_fn22(mk_a8_uint8_t *v0, uint8_t v1) {
    (void)&v0;
    (void)&v1;
    MK_UNUSED_LOCAL uint64_t v2, v5, v8, v10, v12, v13, v14, v16;
    MK_UNUSED_LOCAL uint8_t v3, v4, v6, v7, v9, v11, v15;
    v2 = UINT64_C(0);
    for (;;) {
        v3 = ((uint64_t)(v2) < (uint64_t)(UINT64_C(8)));
        if (v3) {
            v5 = (v2) % UINT64_C(8);
            v6 = (*v0).data[v5];
            v7 = !(((v6) == (v1)));
            v4 = v7;
        }
        else {
            v4 = 0;
        }
        if (!(v4)) break;
        v8 = mk_i_narrow((uint64_t)(v2) + (uint64_t)(UINT64_C(1)), 64);
        v2 = v8;
    }
    v9 = ((uint64_t)(v2) >= (uint64_t)(UINT64_C(8)));
    if (v9) {
        return (mk_unit){0};
    }
    v10 = v2;
    if (v10 < UINT64_C(7) && UINT64_C(7) <= UINT64_C(8) && UINT64_C(1) <= UINT64_C(8) && UINT64_C(7) <= UINT64_C(8) - UINT64_C(1) && mk_bulk_copy8(((*v0).data + v10), ((*v0).data + (UINT64_C(1) + v10)), UINT64_C(7) - v10, NULL)) v10 = UINT64_C(7);
    for (;;) {
        v11 = ((uint64_t)(v10) < (uint64_t)(UINT64_C(7)));
        if (!(v11)) break;
        v12 = (v10) % UINT64_C(8);
        v13 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 64);
        v14 = (v13) % UINT64_C(8);
        v15 = (*v0).data[v14];
        (*v0).data[v12] = v15;
        v16 = mk_i_narrow((uint64_t)(v10) + (uint64_t)(UINT64_C(1)), 64);
        v10 = v16;
    }
    (*v0).data[7] = UINT64_C(8);
    return (mk_unit){0};
}
static uint64_t mk_fn23(uint64_t v0, uint64_t v1) {
    (void)&v0;
    (void)&v1;
    uint64_t v2;
    (void)&v2;
    v2 = mk_i_narrow((uint64_t)(v0) + (uint64_t)(v1), 64);
    return v2;
}
static uint64_t mk_fn24(uint64_t v0) {
    (void)&v0;
    uint64_t v2;
    (void)&v2;
    uint8_t v3;
    (void)&v3;
    uint64_t v4;
    (void)&v4;
    uint64_t v5;
    (void)&v5;
    uint32_t v6;
    (void)&v6;
    uint64_t v7;
    (void)&v7;
    v2 = mk_fn19(v0);
    v3 = ((v2) == (UINT64_C(0)));
    if (v3) {
        v4 = UINT64_C(0);
    }
    else {
        v5 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(UINT64_C(1)), 64);
        v6 = mk_i_narrow((uint64_t)(v5), 32);
        v7 = mk_i_narrow((uint64_t)(UINT64_C(1)) << ((uint64_t)(v6) & 63U), 64);
        v4 = mk_i_narrow((uint64_t)(v0) ^ (uint64_t)(v7), 64);
    }
    return v4;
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
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5joint_rebuild(uint64_t v0, uint64_t v1, uint64_t v2) {
    return mk_fn6(v0, v1, v2);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_5joint_others(uint64_t v0, uint64_t v1) {
    return mk_fn7(v0, v1);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_5joint_place(const mk_a8_uint64_t *v0, uint64_t v1) {
    return mk_fn8((mk_a8_uint64_t *)v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5joint_load(const mk_slice_uint64_t *v0, mk_slice_uint64_t *v1) {
    return mk_fn9((mk_slice_uint64_t *)v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5joint_open(mk_slice_uint64_t *v0, uint64_t v1) {
    return mk_fn10(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5joint_close(mk_slice_uint64_t *v0, uint64_t v1) {
    return mk_fn11(v0, v1);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5joint_add(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, mk_a8_uint8_t *v2, uint64_t v3, uint64_t v4, uint64_t v5) {
    return mk_fn12(v0, v1, v2, v3, v4, v5);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5joint_remove(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, mk_a8_uint8_t *v2, uint64_t v3, uint64_t v4) {
    return mk_fn13(v0, v1, v2, v3, v4);
}
__attribute__((visibility("default"))) uint8_t makoto_6kasumi_5joint_shift(mk_slice_uint64_t *v0, mk_a8_uint64_t *v1, uint64_t v2, uint64_t v3, uint64_t v4) {
    return mk_fn14(v0, v1, v2, v3, v4);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_5joint_highest(uint64_t v0) {
    return mk_fn15(v0);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_5joint_fold_row(uint64_t v0, uint64_t v1, uint64_t v2, uint64_t v3, uint64_t v4, uint64_t v5, uint64_t v6, uint64_t v7, uint64_t v8, uint64_t v9, uint64_t *v10, uint64_t *v11, uint64_t *v12, uint64_t *v13, uint64_t *v14, uint64_t *v15, uint64_t *v16, uint64_t *v17, uint64_t *v18) {
    return mk_fn16(v0, v1, v2, v3, v4, v5, v6, v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_5joint_settle(const mk_a9_uint64_t *v0, const mk_a8_uint8_t *v1, uint64_t v2, mk_a64_uint64_t *v3) {
    return mk_fn17((mk_a9_uint64_t *)v0, (mk_a8_uint8_t *)v1, v2, v3);
}
__attribute__((visibility("default"))) uint64_t makoto_6kasumi_5joint_fold_class(const mk_slice_mk_a9_uint64_t *v0, const mk_a8_uint64_t *v1, uint64_t v2, mk_a64_uint64_t *v3, uint64_t *v4) {
    return mk_fn18((mk_slice_mk_a9_uint64_t *)v0, (mk_a8_uint64_t *)v1, v2, v3, v4);
}
