/* Kernel: the container closes — cons/first/tail/collect/max over
   ints. Mirrors containers.ds exactly: a prepend ladder builds a
   15000-element array (each prepend copies the whole predecessor into
   a fresh array), a head/tail drain walks it down one element per
   iteration keeping a running max (tail copies the remainder each
   step), 150 fresh copies re-read the full array, and the first
   element pins the head. The empty answers map the ds checked read's
   none side to -1. Every integer intermediate stays non-negative
   below 2^47. */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
    size_t n = 0;
    long long *xs = NULL;
    for (long long i = 0; i < 15000; i++) {
        long long v = (i * 37) % 900 + 100;
        long long *fresh = malloc((n + 1) * sizeof *fresh);
        fresh[0] = v;
        if (n > 0) {
            memcpy(fresh + 1, xs, n * sizeof *fresh);
            free(xs);
        }
        xs = fresh;
        n++;
    }
    long long m = 0;
    long long *rest = xs;
    size_t rn = n;
    int rest_fresh = 0;
    for (long long c = 0; c < 15000; c++) {
        long long v = rn > 0 ? rest[0] : -1;
        if (v > m) {
            m = v;
        }
        size_t nn = rn > 0 ? rn - 1 : 0;
        long long *nxt = malloc((nn > 0 ? nn : 1) * sizeof *nxt);
        if (nn > 0) {
            memcpy(nxt, rest + 1, nn * sizeof *nxt);
        }
        if (rest_fresh) {
            free(rest);
        }
        rest = nxt;
        rest_fresh = 1;
        rn = nn;
    }
    long long total = 0;
    for (long long r = 0; r < 150; r++) {
        long long *ys = malloc(n * sizeof *ys);
        memcpy(ys, xs, n * sizeof *ys);
        total += (long long)n;
        free(ys);
    }
    long long first_v = n > 0 ? xs[0] : -1;
    printf("result: %lld %lld %lld %lld\n", (long long)n, m, total, first_v);
    free(rest);
    free(xs);
    return 0;
}
