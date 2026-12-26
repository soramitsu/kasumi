// The unit under test is included, so the static functions of an executable can be called. -DUNIT, -DTABLE.
#include <setjmp.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static _Atomic long live, total;
static void *cnt_malloc(size_t n) { void *p = malloc(n); live += p != 0; total++; return p; }
static void *cnt_calloc(size_t a, size_t n) { void *p = calloc(a, n); live += p != 0; total++; return p; }
static void *cnt_realloc(void *q, size_t n) { void *p = realloc(q, n); live += p != 0 && q == 0; total++; return p; }
static void cnt_free(void *p) { live -= p != 0; free(p); }
static jmp_buf env; static _Noreturn void my_exit(int s) { longjmp(env, 1000 + s); }
#define malloc cnt_malloc
#define calloc cnt_calloc
#define realloc cnt_realloc
#define free cnt_free
#define exit my_exit
#define main unit_main
#include UNIT
#ifdef RTHEAP
void *mk_heap_alloc(uint64_t n, uint64_t a) { (void)a; return cnt_malloc(n ? n : 1); }
void *mk_heap_realloc(void *p, uint64_t o, uint64_t n, uint64_t a) { (void)o; (void)a; return cnt_realloc(p, n); }
void mk_heap_free(void *p, uint64_t n, uint64_t a) { (void)n; (void)a; cnt_free(p); }
#endif
#ifdef RTTASK
/* A sequential stand-in: the task runs in spawn and its record lives until join or detach. */
struct record { uint64_t size; _Alignas(16) char value[64]; };
uint64_t mk_rt_spawn(void (*entry)(void *, void *), void *block, uint64_t size) { struct record *r = cnt_calloc(1, sizeof *r); r->size = size; entry(block, r->value); return (uint64_t)(uintptr_t)r; }
void mk_rt_join(uint64_t t, void *out) { struct record *r = (void *)(uintptr_t)t; memcpy(out, r->value, r->size); cnt_free(r); }
void mk_rt_detach(uint64_t t, void (*drop)(void *)) { struct record *r = (void *)(uintptr_t)t; if (drop) drop(r->value); cnt_free(r); }
void mk_rt_cancel(uint64_t t) { (void)t; }
void mk_rt_yield(void) {}
int64_t mk_rt_park(uint64_t d) { (void)d; return 0; }
void mk_rt_unpark(uint64_t d) { (void)d; }
uint64_t mk_rt_current(void) { return 1; }
uint64_t mk_rt_task_id(uint64_t t) { return t; }
uint32_t mk_rt_workers(void) { return 1; }
void mk_rt_main(int c, char **v, void (*f)(void *), void *a, uint32_t x, uint32_t y) { (void)c; (void)v; (void)f; (void)a; (void)x; (void)y; }
void mk_rt_main_single(int c, char **v, void (*f)(void *), void *a, uint32_t x, uint32_t y) { mk_rt_main(c, v, f, a, x, y); }
void mk_rt_set_max_handles(uint32_t n) { (void)n; }
#endif
#ifdef RTLOCK
static int held;
void mk_rt_lock(mk_lock *l) { (void)l; if (held++) abort(); }
void mk_rt_unlock(mk_lock *l) { (void)l; if (--held) abort(); }
#endif
#undef malloc
#undef calloc
#undef realloc
#undef free
#undef exit
#undef main
typedef struct { uint64_t v; void *b; size_t n; } arg;
#include TABLE
int main(int argc, char **argv) { (void)argc; (void)cnt_malloc; (void)cnt_calloc; (void)cnt_realloc; (void)cnt_free; (void)my_exit;
    FILE *in = fopen(argv[1], "r"), *out = fopen(argv[2], "w"); static char *line; static size_t cap;
    while (getline(&line, &cap, in) > 0) {
        char *s = line + 1; int id = (int)strtoul(s, &s, 10); static arg a[8]; static int na; na = 0;
        while (*s == ' ') { char *k = ++s; while (*s != ':') s++; *s++ = 0; arg *x = &a[na++]; memset(x, 0, sizeof *x);
            int w = !strcmp(k, "u8s") ? 1 : !strcmp(k, "u32s") ? 4 : 0; if (!w) { x->v = strtoull(s, &s, 10); continue; }
            size_t c = 0; if (*s != ' ' && *s != '\n') { c = 1; for (char *q = s; *q && *q != ' ' && *q != '\n'; q++) c += *q == ','; }
            x->n = c; x->b = malloc(c * w + 1);
            for (size_t i = 0; i < c; i++) { uint64_t v = strtoull(s, &s, 10); if (w == 1) ((uint8_t *)x->b)[i] = (uint8_t)v; else ((uint32_t *)x->b)[i] = (uint32_t)v; if (*s == ',') s++; } }
        long before = live; int sig = setjmp(env);
        if (!sig) { unsigned long long r = call(id, a); fprintf(out, "R %llu ", r); for (size_t i = 0; i < a[4].n; i++) fprintf(out, i ? ",%u" : "%u", ((uint32_t *)a[4].b)[i]); fprintf(out, " |%ld\n", live - before); }
        else fprintf(out, "C%d |0\n", sig);
        for (int i = 0; i < na; i++) free(a[i].b); }
    fprintf(out, "total %ld\n", (long)total); fclose(out); return 0; }
