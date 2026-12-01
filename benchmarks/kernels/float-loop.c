/* Kernel: f64 loop — float mul/add/compare per iteration with a
   conditional rescale. Mirrors float-loop.ds exactly; the printed value
   is an odd fourth (x.25 or x.75), exact in binary, so the peers'
   shortest representations agree. %.17g round-trips every double and
   %g strips trailing zeros, which lands on the same digits. */

#include <stdio.h>

int main(void) {
    double x = 0.25;
    double half = 0.0;
    for (long long i = 0; i < 10000000; i++) {
        x = x * 1.5 + 0.25;
        if (x > 1000000.0) {
            x = x * 0.25;
            half = half + 0.5;
        }
    }
    printf("result: %.17g\n", half + 0.25);
    return 0;
}
