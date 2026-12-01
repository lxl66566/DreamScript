/* Kernel: hot mutation loop — integer mul/add/mod per iteration plus a
   parity branch. Mirrors loops-arith.ds exactly (Lehmer generator,
   every value below 2^47 so C long long sees the same values as the
   peers). */

#include <stdio.h>

int main(void) {
    long long x = 1;
    long long acc = 0;
    for (long long i = 0; i < 10000000; i++) {
        x = (x * 48271) % 2147483647;
        if (x % 2 == 0) {
            acc += x % 97;
        } else {
            acc += x % 89;
        }
    }
    printf("result: %lld\n", acc);
    return 0;
}
