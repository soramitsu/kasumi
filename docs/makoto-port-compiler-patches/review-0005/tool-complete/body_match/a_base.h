#ifndef MAKOTO_HEADER_2rv
#define MAKOTO_HEADER_2rv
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
typedef struct { uint8_t *data; uint64_t len; } makoto_2rv_slice_uint8_t;
_Static_assert(offsetof(makoto_2rv_slice_uint8_t, data) == 0 && offsetof(makoto_2rv_slice_uint8_t, len) == 8 && sizeof(makoto_2rv_slice_uint8_t) == 16, "makoto_2rv_slice_uint8_t layout");
uint64_t makoto_2rv_4main_l1(const makoto_2rv_slice_uint8_t *v0, const makoto_2rv_slice_uint8_t *v1, uint64_t v2, uint64_t *v3);
uint64_t makoto_2rv_4main_l2(const makoto_2rv_slice_uint8_t *v0, const makoto_2rv_slice_uint8_t *v1, uint64_t v2, uint64_t *v3);
uint64_t makoto_2rv_4main_l3(const makoto_2rv_slice_uint8_t *v0, const makoto_2rv_slice_uint8_t *v1, uint64_t v2, uint64_t *v3);
uint64_t makoto_2rv_4main_l4(const makoto_2rv_slice_uint8_t *v0, const makoto_2rv_slice_uint8_t *v1, uint64_t v2, uint64_t *v3);
#endif
