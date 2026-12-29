// Reads the text inputs and calls one function per line. "table.inc" defines names, order and the calls. W T V Y F are the scalars behind &mut.
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include LIBH
static sigjmp_buf env;
static void on(int s) { siglongjmp(env, s); }
#ifdef CK
_Noreturn void my_exit(int s) { siglongjmp(env, 1000 + s); }
static char msg[600]; static size_t msgn;
size_t my_fwrite(const void *p, size_t a, size_t n, FILE *f) { (void)f; msgn = a * n < 599 ? a * n : 599; memcpy(msg, p, msgn); return n; }
#endif
static uint64_t W, T; static uint32_t V; static int64_t Y; static uint8_t F;
typedef struct { uint64_t v; void *b; size_t n; } arg;
static char *line; static size_t cap;
#include "table.inc"
static uint64_t num(char **s) { int neg = **s == '-'; if (neg) ++*s; uint64_t v = strtoull(*s, s, 10); return neg ? 0 - v : v; }
int main(int argc, char **argv) { (void)argc;
    FILE *in = fopen(argv[1], "r"), *out = fopen(argv[2], "w");
    static char stack[1 << 16]; stack_t ss = { .ss_sp = stack, .ss_size = sizeof stack }; sigaltstack(&ss, 0);
    struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_handler = on; sa.sa_flags = SA_NODEFER | SA_ONSTACK; sigaction(SIGVTALRM, &sa, 0);
#ifndef SAN
    int sigs[] = { SIGSEGV, SIGBUS, SIGABRT, SIGTRAP, SIGILL, SIGFPE }; for (int i = 0; i < 6; i++) sigaction(sigs[i], &sa, 0);
#endif
    while (getline(&line, &cap, in) > 0) {
        char *s = line + 1; int id = (int)strtoul(s, &s, 10); static arg a[20]; int na = 0;
        while (*s == ' ') { char *k = ++s; while (*s != ':') s++; *s++ = 0; arg *x = &a[na++]; memset(x, 0, sizeof *x);
            int w = !strcmp(k, "u8s") ? 1 : !strcmp(k, "u32s") ? 4 : 0; if (!w) { x->v = num(&s); continue; }
            size_t c = 0; if (*s != ' ' && *s != '\n') { c = 1; for (char *q = s; *q && *q != ' ' && *q != '\n'; q++) c += *q == ','; }
            x->n = c; x->b = c ? malloc(c * w) : 0;
            for (size_t i = 0; i < c; i++) { uint64_t v = num(&s); if (w == 1) ((uint8_t *)x->b)[i] = (uint8_t)v; else ((uint32_t *)x->b)[i] = (uint32_t)v; if (*s == ',') s++; } }
        void *own[20]; for (int i = 0; i < na; i++) own[i] = a[i].b;
#ifndef SAN
        // Slices with the contents of a part of the first one are that part.
        for (int i = 1; i < 3; i++) if (a[i].n && a[i].n <= a[0].n) { char *e = (char *)a[0].b + a[0].n - a[i].n; if (!memcmp(e, a[i].b, a[i].n)) a[i].b = e; else if (!memcmp(a[0].b, a[i].b, a[i].n)) a[i].b = a[0].b; }
#endif
        W = a[11].v; T = a[12].v; V = (uint32_t)a[13].v; Y = (int64_t)a[14].v; F = (uint8_t)a[15].v;
        int sig = sigsetjmp(env, 1); unsigned long long r = 0;
        if (!sig) { struct itimerval t = { .it_value = { .tv_usec = TLIMIT } }; setitimer(ITIMER_VIRTUAL, &t, 0); r = call(id, a); }
        struct itimerval z = {0}; setitimer(ITIMER_VIRTUAL, &z, 0);
        if (sig == SIGVTALRM) fprintf(out, "T\n");
        else { if (sig) fprintf(out, "S%d", sig); else fprintf(out, "R %llu", r);
#ifdef CK
            if (sig) { for (size_t i = 0; i < msgn; i++) if (msg[i] == 10) msg[i] = 32; fprintf(out, " %.*s", (int)msgn, msg); }
#endif
            fprintf(out, " %llu %llu %u %lld %u\n", (unsigned long long)W, (unsigned long long)T, V, (long long)Y, F); }
        for (int i = 0; i < na; i++) free(own[i]); }
    fclose(out); return 0; }
