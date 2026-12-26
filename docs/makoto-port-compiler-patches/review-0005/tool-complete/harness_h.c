// Runs one call per input line and reports the result, the memory and the heap blocks that the call left.
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include LIBH
static long live, total;
void *cnt_malloc(size_t n) { void *p = malloc(n); live += p != 0; total++; return p; }
void *cnt_calloc(size_t a, size_t n) { void *p = calloc(a, n); live += p != 0; total++; return p; }
void *cnt_realloc(void *q, size_t n) { void *p = realloc(q, n); live += p != 0 && q == 0; total++; return p; }
void cnt_free(void *p) { live -= p != 0; free(p); }
static sigjmp_buf env; static char msg[2048]; static size_t msgn;
_Noreturn void my_exit(int s) { siglongjmp(env, 1000 + s); }
size_t my_fwrite(const void *p, size_t a, size_t n, FILE *f) { (void)f; msgn = a * n < 2047 ? a * n : 2047; memcpy(msg, p, msgn); return n; }
static void on(int s) { siglongjmp(env, s); }
static uint64_t num(char **s) { return strtoull(*s, s, 10); }
typedef struct { uint64_t v; void *b; size_t n; } arg;
#include "table.inc"
int main(int argc, char **argv) { (void)argc;
    FILE *in = fopen(argv[1], "r"), *out = fopen(argv[2], "w"); static char *line; static size_t cap;
#ifndef SAN
    struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_handler = on; sa.sa_flags = SA_NODEFER;
    sigaction(SIGVTALRM, &sa, 0); sigaction(SIGSEGV, &sa, 0); sigaction(SIGBUS, &sa, 0); sigaction(SIGABRT, &sa, 0); sigaction(SIGTRAP, &sa, 0);
#endif
    while (getline(&line, &cap, in) > 0) {
        char *s = line + 1; int id = (int)num(&s); static arg a[8]; static int na; na = 0;
        while (*s == ' ') { char *k = ++s; while (*s != ':') s++; *s++ = 0; arg *x = &a[na++]; memset(x, 0, sizeof *x);
            int w = !strcmp(k, "u8s") ? 1 : !strcmp(k, "u32s") ? 4 : 0; if (!w) { x->v = num(&s); continue; }
            size_t c = 0; if (*s != ' ' && *s != '\n') { c = 1; for (char *q = s; *q && *q != ' ' && *q != '\n'; q++) c += *q == ','; }
            x->n = c; x->b = c ? malloc(c * w) : 0;
            for (size_t i = 0; i < c; i++) { uint64_t v = num(&s); if (w == 1) ((uint8_t *)x->b)[i] = (uint8_t)v; else ((uint32_t *)x->b)[i] = (uint32_t)v; if (*s == ',') s++; } }
        live = 0; msgn = 0; int sig = sigsetjmp(env, 1);
        if (!sig) {
#ifndef SAN
            struct itimerval t = { .it_value = { .tv_usec = 20000 } }; setitimer(ITIMER_VIRTUAL, &t, 0);
#endif
            unsigned long long r = call(id, a); fprintf(out, "R %llu ", r); for (size_t i = 0; i < a[4].n; i++) fprintf(out, i ? ",%u" : "%u", ((uint32_t *)a[4].b)[i]); fprintf(out, " |%ld\n", live);
        } else if (sig == SIGVTALRM) fprintf(out, "T |0\n"); else { fprintf(out, "C%d %.*s %s", sig, (int)(msgn ? msgn - 1 : 0), msg, ""); for (size_t i = 0; i < a[4].n; i++) fprintf(out, i ? ",%u" : "%u", ((uint32_t *)a[4].b)[i]); fprintf(out, " |0\n"); }
        struct itimerval z = {0}; setitimer(ITIMER_VIRTUAL, &z, 0);
        for (int i = 0; i < na; i++) free(a[i].b); }
    fprintf(out, "total %ld\n", total); fclose(out); return 0; }
