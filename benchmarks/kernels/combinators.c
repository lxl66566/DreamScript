/* Kernel: the lambda combinators — map/filter/reduce chains over int
   and string arrays with non-capturing function pointers. Mirrors
   combinators.ds exactly: a 10000-element int list built by push, 250
   rounds of map (x*2), filter (x % 3 == 0), reduce (sum), then a
   1000-element string list and 40 rounds of map (suffix concat),
   filter (len < 5), reduce (concat join), checksummed by length. Every
   lambda is non-capturing, so the calls measure dispatch alone. Every
   integer intermediate stays non-negative below 2^47. */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef long long (*int_fn)(long long);
typedef int (*int_pred)(long long);

typedef long long (*int_binop)(long long, long long);

static long long dbl(long long x) {
    return x * 2;
}

static int mod3(long long x) {
    return x % 3 == 0;
}

static long long add2(long long a, long long b) {
    return a + b;
}

static long long *map_int(const long long *xs, size_t n, int_fn f) {
    long long *out = malloc(n * sizeof *out);
    for (size_t i = 0; i < n; i++) {
        out[i] = f(xs[i]);
    }
    return out;
}

static long long *filter_int(const long long *xs, size_t n, int_pred f, size_t *kept) {
    long long *out = malloc(n * sizeof *out);
    size_t m = 0;
    for (size_t i = 0; i < n; i++) {
        if (f(xs[i])) {
            out[m++] = xs[i];
        }
    }
    *kept = m;
    return out;
}

static long long reduce_int(const long long *xs, size_t n, long long init, int_binop f) {
    long long acc = init;
    for (size_t i = 0; i < n; i++) {
        acc = f(acc, xs[i]);
    }
    return acc;
}

/* map over strings: a fresh concatenated string per element */
static char **map_str(char **xs, size_t n) {
    char **out = malloc(n * sizeof *out);
    for (size_t i = 0; i < n; i++) {
        size_t wl = strlen(xs[i]);
        char *r = malloc(wl + 2);
        memcpy(r, xs[i], wl);
        r[wl] = '!';
        r[wl + 1] = '\0';
        out[i] = r;
    }
    return out;
}

static char **filter_str(char **xs, size_t n, size_t *kept) {
    char **out = malloc(n * sizeof *out);
    size_t m = 0;
    for (size_t i = 0; i < n; i++) {
        if (strlen(xs[i]) < 5) {
            out[m++] = xs[i];
        }
    }
    *kept = m;
    return out;
}

/* reduce (concat join): one fresh string per step */
static char *join_str(char **xs, size_t n) {
    size_t len = 0;
    char *acc = malloc(1);
    acc[0] = '\0';
    for (size_t i = 0; i < n; i++) {
        size_t bl = strlen(xs[i]);
        acc = realloc(acc, len + bl + 1);
        memcpy(acc + len, xs[i], bl + 1);
        len += bl;
    }
    return acc;
}

int main(void) {
    const size_t nx = 10000;
    long long *xs = malloc(nx * sizeof *xs);
    for (long long i = 0; i < (long long)nx; i++) {
        xs[i] = (i * 37) % 900 + 100;
    }
    long long sum = 0;
    for (long long r = 0; r < 250; r++) {
        long long *doubled = map_int(xs, nx, dbl);
        size_t nk;
        long long *kept = filter_int(doubled, nx, mod3, &nk);
        sum += reduce_int(kept, nk, 0, add2);
        free(kept);
        free(doubled);
    }
    const size_t ny = 1000;
    char **ys = malloc(ny * sizeof *ys);
    for (size_t j = 0; j < ny; j++) {
        char buf[16];
        sprintf(buf, "w%lld", (long long)(j % 40));
        ys[j] = malloc(strlen(buf) + 1);
        memcpy(ys[j], buf, strlen(buf) + 1);
    }
    long long lensum = 0;
    for (long long q = 0; q < 40; q++) {
        char **banged = map_str(ys, ny);
        size_t ns;
        char **shorts = filter_str(banged, ny, &ns);
        char *joined = join_str(shorts, ns);
        lensum += (long long)strlen(joined);
        free(joined);
        free(shorts);
        for (size_t i = 0; i < ny; i++) {
            free(banged[i]);
        }
        free(banged);
    }
    printf("result: %lld %lld %lld %lld\n", sum, (long long)nx, lensum, (long long)ny);
    for (size_t i = 0; i < ny; i++) {
        free(ys[i]);
    }
    free(ys);
    free(xs);
    return 0;
}
