/* Kernel: build strings then reprocess them — sprintf interpolation,
   concat, char scanning, substring cuts, parse. Mirrors strings.ds
   exactly: pieces are three digits plus ';', each group of a thousand
   segments is built into one piece then concatenated, accumulators
   seed with the empty string. Every intermediate stays a non-negative
   int below 2^47. */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
    char *s = malloc(100001);
    size_t len = 0;
    for (long long gi = 0; gi < 25; gi++) {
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
    long long sum = 0;
    size_t start = 0;
    for (size_t j = 0; j < len; j++) {
        if (s[j] == ';') {
            long long v = 0;
            for (size_t p = start; p < j; p++) {
                v = v * 10 + (s[p] - '0');
            }
            sum += v;
            start = j + 1;
        }
    }
    printf("result: %lld %lld\n", sum, (long long)len);
    free(s);
    return 0;
}
