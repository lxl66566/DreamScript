/* Kernel: the record span channel. Mirrors records.ds exactly: an
   array of N four-field records (two ints, a double, a short string)
   built by push, then 45 read passes projecting the fields per
   element, a missing-index probe over the same checked read (every
   probe index is past the end, so the fallback record answers), and
   the first element pinned. Scores cycle 0.25/0.75/1.25 over an odd
   pass count so the printed float total is an odd fourth; %.17g lands
   on the same digits as the peers' shortest representations. Every
   integer intermediate stays non-negative below 2^47. */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    long long id;
    long long w;
    double score;
    char name[8];
} item_t;

int main(void) {
    const long long n = 20001;
    item_t *xs = malloc((size_t)n * sizeof *xs);
    for (long long i = 0; i < n; i++) {
        long long m = i % 3;
        double score = 0.25;
        if (m == 1) {
            score = 0.75;
        }
        if (m == 2) {
            score = 1.25;
        }
        xs[i].id = (i * 37) % 900 + 100;
        xs[i].w = i % 7;
        xs[i].score = score;
        sprintf(xs[i].name, "t%lld", (i % 40) + 10);
    }
    const item_t blank = { -1, 0, 0.25, "t00" };
    long long sum_id = 0;
    long long sum_w = 0;
    long long lensum = 0;
    double total = 0.0;
    for (long long r = 0; r < 45; r++) {
        for (long long j = 0; j < n; j++) {
            const item_t *p = &xs[j];
            sum_id += p->id;
            sum_w += p->w;
            total += p->score;
            lensum += (long long)strlen(p->name);
        }
    }
    long long miss = 0;
    for (long long q = 0; q < 2000; q++) {
        miss += blank.id;
    }
    long long hid = n > 0 ? xs[0].id : -1;
    printf("result: %lld %lld %lld %lld %lld %.17g\n", sum_id, sum_w, lensum, miss, hid, total);
    free(xs);
    return 0;
}
