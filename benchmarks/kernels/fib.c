/* Kernel: naive recursive fib — call overhead and integer add per call.
   Mirrors fib.ds exactly (fib(34), i64/f64-exact range). */

#include <stdio.h>

static long long fib(long long n) {
    if (n < 2) {
        return n;
    }
    return fib(n - 1) + fib(n - 2);
}

int main(void) {
    printf("result: %lld\n", fib(34));
    return 0;
}
