// Reads the text inputs of the driver and calls one function per line. -DTABLE defines the calls.
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include LIBH
typedef SLICE8 slice8;
#ifdef SLICE32
typedef SLICE32 slice32;
#endif
static sigjmp_buf env; static char msg[4096]; static size_t msgn; _Noreturn void my_exit(int s) { siglongjmp(env, 1000 + s); }
size_t my_fwrite(const void *p, size_t a, size_t n, FILE *f) { (void)f; msgn = a * n < 4095 ? a * n : 4095; memcpy(msg, p, msgn); return n; }
static uint64_t W, T; static uint32_t U;
static void on(int s) { siglongjmp(env, s); }
typedef struct { int kind; uint64_t v; uint8_t *b; uint32_t *w; size_t n; } arg;
static char *line; static size_t cap;
#include "table.inc"
static uint64_t num(char **s) { int neg = **s == '-'; if (neg) ++*s; uint64_t v = strtoull(*s, s, 10); return neg ? 0 - v : v; }
int main(int argc, char **argv) {
    FILE *in = fopen(argv[1], "r"), *out = fopen(argv[2], "w");
    (void)argc;
    static char stack[1 << 16];
    stack_t ss = { .ss_sp = stack, .ss_size = sizeof stack };
    sigaltstack(&ss, 0);
    struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_handler = on; sa.sa_flags = SA_NODEFER | SA_ONSTACK;
    sigaction(SIGVTALRM, &sa, 0); 
#ifndef SAN
    sigaction(SIGSEGV, &sa, 0); sigaction(SIGBUS, &sa, 0); sigaction(SIGABRT, &sa, 0); sigaction(SIGTRAP, &sa, 0); sigaction(SIGILL, &sa, 0); sigaction(SIGFPE, &sa, 0);
#endif
    while (getline(&line, &cap, in) > 0) {
        char *s = line; int id = 0;
        while (*s != 'f') s++;
        id = atoi(s + 1);
        while (*s != ' ') s++;
        arg a[16]; int na = 0;
        while (*s == ' ') {
            s++; char *k = s; while (*s != ':') s++; *s++ = 0;
            arg *x = &a[na++]; memset(x, 0, sizeof *x);
            size_t kl = strlen(k);
            if (!strcmp(k, "u8s") || !strcmp(k, "u32s")) {
                size_t c = 0; for (char *q = s; *q && *q != ' ' && *q != '\n'; q++) c += *q == ',';
                size_t count = (*s == ' ' || *s == '\n' || !*s) ? 0 : c + 1;
                x->n = count; x->kind = kl;
                if (!strcmp(k, "u8s")) { x->b = count ? malloc(count) : 0; for (size_t i = 0; i < count; i++) { x->b[i] = (uint8_t)num(&s); if (*s == ',') s++; } }
                else { x->w = count ? malloc(4 * count) : 0; for (size_t i = 0; i < count; i++) { x->w[i] = (uint32_t)num(&s); if (*s == ',') s++; } }
            } else x->v = num(&s);
        }
        int sig = sigsetjmp(env, 1);
        if (!sig) {
            struct itimerval t = { .it_value = { .tv_usec = TLIMIT } }; setitimer(ITIMER_VIRTUAL, &t, 0);
            call(id, a, out);
        } else if (sig == SIGVTALRM) fprintf(out, "T\n"); else { for (size_t i = 0; i < msgn; i++) if (msg[i] == 10) msg[i] = 32; fprintf(out, "C%d %.*s", sig, (int)msgn, msg); fprintf(out, " | %llu %llu %u |", (unsigned long long)W, (unsigned long long)T, U); for (int k = 0; k < na; k++) for (size_t i = 0; i < a[k].n; i++) fprintf(out, " %u", a[k].b ? a[k].b[i] : a[k].w[i]); fprintf(out, "\n"); }
        struct itimerval z = {0}; setitimer(ITIMER_VIRTUAL, &z, 0);
        for (int i = 0; i < na; i++) { free(a[i].b); free(a[i].w); }
    }
    fclose(out);
    return 0;
}
