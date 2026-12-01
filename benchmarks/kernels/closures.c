/* Kernel: the closure surface — capturing closures built and called in
   hot loops. Mirrors closures.ds exactly: a named int factory (one
   heap-allocated closure per iteration, freed after the call), a const
   closure over an immutable local with the accumulator threaded
   through every call, a value-position factory answering a fresh
   closure per call, and a string factory whose capture is a copied
   string. Captures stay immutable. Every intermediate stays
   non-negative below 2^47. */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    long long k;
} adder_t;

static long long adder_call(const adder_t *c, long long y) {
    return y + c->k;
}

static adder_t *make_adder(long long k) {
    adder_t *c = malloc(sizeof *c);
    c->k = k;
    return c;
}

static long long step_call(const adder_t *c, long long acc, long long x) {
    return acc + x * c->k;
}

typedef struct {
    long long a;
} mult_t;

static long long mult_call(const mult_t *c, long long b) {
    return c->a * b + c->a;
}

static mult_t *mk(long long a) {
    mult_t *c = malloc(sizeof *c);
    c->a = a;
    return c;
}

typedef struct {
    char *s;
    size_t slen;
} suffix_t;

static char *suffix_call(const suffix_t *c, const char *w) {
    size_t wl = strlen(w);
    char *out = malloc(wl + c->slen + 1);
    memcpy(out, w, wl);
    memcpy(out + wl, c->s, c->slen + 1);
    return out;
}

static suffix_t *make_suffix(const char *s) {
    suffix_t *c = malloc(sizeof *c);
    size_t sl = strlen(s);
    c->s = malloc(sl + 1);
    memcpy(c->s, s, sl + 1);
    c->slen = sl;
    return c;
}

int main(void) {
    /* named factory: one closure built and called per iteration */
    long long sum1 = 0;
    for (long long i = 0; i < 800000; i++) {
        adder_t *add = make_adder(i % 97);
        sum1 += adder_call(add, i % 1000);
        free(add);
    }
    /* const closure over an immutable local, accumulator threaded
       through every call */
    adder_t step = { 3 };
    long long acc = 0;
    for (long long j = 0; j < 800000; j++) {
        acc = step_call(&step, acc, j % 13);
    }
    /* value-position factory: the outer call answers a fresh closure
       per call */
    long long sum2 = 0;
    for (long long q = 0; q < 800000; q++) {
        mult_t *g = mk(q % 53);
        sum2 += mult_call(g, q % 71);
        free(g);
    }
    /* string factory: a copied-string capture rides every build and
       call */
    char buf[32];
    char wbuf[32];
    long long lensum = 0;
    for (long long w = 0; w < 400000; w++) {
        sprintf(buf, "-%lld", w % 89);
        suffix_t *bang = make_suffix(buf);
        sprintf(wbuf, "t%lld", w % 17);
        char *tagged = suffix_call(bang, wbuf);
        lensum += (long long)strlen(tagged);
        free(tagged);
        free(bang->s);
        free(bang);
    }
    printf("result: %lld %lld %lld %lld\n", sum1, acc, sum2, lensum);
    return 0;
}
