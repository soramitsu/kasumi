// Instructions of one malloc and free pair for each size, per process. Prints size:instructions where it differs from the size before.
#include <libproc.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
static unsigned long long used(void) { struct rusage_info_v4 r; proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&r); return r.ri_instructions; }
int main(int argc, char **argv) {
    int noise = argc > 1 ? atoi(argv[1]) : 0; void *keep[4096];
    for (int i = 0; i < noise; i++) keep[i & 4095] = malloc(16 + (i * 37) % 4000);
    static const int sizes[] = {64, 128, 192, 200, 216, 256, 512, 576, 1024, 1152, 2048, 2304, 4032, 4096, 4536, 4608};
    for (unsigned s = 0; s < sizeof sizes / sizeof *sizes; s++) {
        enum { N = 200000 };
        for (int i = 0; i < 2000; i++) { void *volatile p = malloc(sizes[s]); free(p); }
        unsigned long long a = used();
        for (int i = 0; i < N; i++) { void *volatile p = malloc(sizes[s]); free(p); }
        printf("%d:%.0f ", sizes[s], (double)(used() - a) / N);
    }
    puts("");
}
