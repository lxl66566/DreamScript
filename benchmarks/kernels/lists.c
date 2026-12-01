/* Kernel: the list surface — split, indexed reads with parse, and
   repeated whole-list concatenations into a fresh list each time.
   Mirrors lists.ds exactly: 20000 three-digit pieces built through
   interpolation (the empty-string seed), one split, 120 checksum
   rounds of indexed reads with parsing, then 32 concat steps and a
   full sweep of the 660000-element result. Elements are short strings;
   each concat copies the element words into a fresh array, matching
   the peer list copies. */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static long long parse_digits(const char *t) {
    long long v = 0;
    for (const char *p = t; *p != '\0'; p++) {
        v = v * 10 + (*p - '0');
    }
    return v;
}

int main(void) {
    const long long n = 20000;
    char *s = malloc((size_t)(n * 4) + 1);
    size_t len = 0;
    for (long long gi = 0; gi < 20; gi++) {
        char *piece = malloc(4001);
        size_t plen = 0;
        for (long long k = 0; k < 1000; k++) {
            long long v = (gi * 1000 + k) * 37 % 900 + 100;
            plen += (size_t)sprintf(piece + plen, "%lld;", v);
        }
        memcpy(s + len, piece, plen);
        len += plen;
        free(piece);
    }
    /* substring(0, n*4-1) chops the trailing ';' */
    len = (size_t)(n * 4 - 1);

    /* split once into n three-digit strings */
    char **parts = malloc((size_t)n * sizeof *parts);
    {
        size_t start = 0;
        size_t idx = 0;
        for (size_t j = 0; j <= len; j++) {
            if (j == len || s[j] == ';') {
                parts[idx] = malloc(j - start + 1);
                memcpy(parts[idx], s + start, j - start);
                parts[idx][j - start] = '\0';
                idx++;
                start = j + 1;
            }
        }
    }
    long long sum = 0;
    for (long long p = 0; p < 120; p++) {
        for (long long i = 0; i < n; i++) {
            sum += parse_digits(parts[i]);
        }
    }
    char **acc = parts;
    long long alen = n;
    int acc_fresh = 0;
    for (long long c = 0; c < 32; c++) {
        char **joined = malloc((size_t)(alen + n) * sizeof *joined);
        memcpy(joined, acc, (size_t)alen * sizeof *joined);
        memcpy(joined + alen, parts, (size_t)n * sizeof *joined);
        if (acc_fresh) {
            free(acc);
        }
        acc = joined;
        acc_fresh = 1;
        alen += n;
    }
    long long total = 0;
    for (long long j = 0; j < n * 33; j++) {
        total += parse_digits(acc[j]);
    }
    printf("result: %lld %lld %lld\n", sum, total, alen);
    for (long long i = 0; i < n; i++) {
        free(parts[i]);
    }
    free(acc);
    free(parts);
    free(s);
    return 0;
}
