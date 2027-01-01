// Instructions of the two allocations that copy a published table (struct and rows), today's Rust and port, on a second thread after mixed use of the heap.
#include <libproc.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
static unsigned long long used(void) { struct rusage_info_v4 r; proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&r); return r.ri_instructions; }
static double pair(size_t a, size_t b) {
    enum { N = 100000 };
    unsigned long long s = 0;
    for (int i = -1000; i < N; i++) { if (!i) s = used(); void *volatile p = malloc(a), *volatile q = malloc(b); free(q); free(p); }
    return (double)(used() - s) / N;
}
static void *run(void *x) {
    void *keep[3000]; unsigned seed = 7;
    for (int i = 0; i < 3000; i++) { seed = seed * 1103515245 + 12345; keep[i] = malloc(16 + (seed >> 16) % 5000); }
    for (int i = 0; i < 3000; i += 2) free(keep[i]);
    static const int rows[] = {3, 8, 32, 63};
    for (int k = 0; k < 4; k++) printf("%d rows Rust %.0f port %.0f | ", rows[k], pair(248, rows[k] * 64), pair(256, rows[k] * 72));
    puts(""); return 0;
}
int main(void) { pthread_t t; pthread_create(&t, 0, run, 0); pthread_join(t, 0); }
