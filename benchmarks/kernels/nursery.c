/* Kernel: the fiber path — spawn/join nursery cycles. Mirrors
   nursery.ds with pthreads: each spawn is one pthread_create and the
   join drive is one pthread_join per child, the closest C shape to the
   fiber path (the peers use coroutines or microtasks; the golden pins
   the arithmetic, not the internal model). Every 100th cycle a child of
   a child nests a second create/join pair (the interlock's
   join-across-levels shape). Children write into per-cycle slots; the
   drive alone folds them into the out-list, mirroring the ds seam
   where a spawned body never holds a mut window over an outlived
   binding. Every integer intermediate stays non-negative below 2^47. */

#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define LABEL "fiber-probe"

typedef struct {
    long long i;
    long long v;
} slot_t;

static void *child_a(void *arg) {
    slot_t *s = arg;
    s->v = (s->i % 97) + (s->i % 13);
    return NULL;
}

static void *child_b(void *arg) {
    slot_t *s = arg;
    s->v = (long long)strlen(LABEL) + s->i % 11;
    return NULL;
}

static void *grandchild(void *arg) {
    slot_t *s = arg;
    s->v = (long long)strlen(LABEL) + s->i % 7;
    return NULL;
}

static void *deep_child(void *arg) {
    slot_t *sub = arg;
    slot_t *inner = malloc(sizeof *inner);
    inner->i = sub->i;
    pthread_t t;
    pthread_create(&t, NULL, grandchild, inner);
    pthread_join(t, NULL);
    sub->v = inner->v;
    free(inner);
    return NULL;
}

static long long deep(long long i) {
    slot_t sub = { i, 0 };
    pthread_t t;
    pthread_create(&t, NULL, deep_child, &sub);
    pthread_join(t, NULL);
    return sub.v;
}

int main(void) {
    const long long n = 200000;
    long long *out = malloc(2 * (size_t)n * sizeof *out);
    long long deep_sum = 0;
    long long m = 0;
    for (long long i = 0; i < n; i++) {
        slot_t a = { i, 0 };
        slot_t b = { i, 0 };
        pthread_t ta;
        pthread_t tb;
        pthread_create(&ta, NULL, child_a, &a);
        pthread_create(&tb, NULL, child_b, &b);
        pthread_join(ta, NULL);
        pthread_join(tb, NULL);
        out[m++] = a.v;
        out[m++] = b.v;
        if (i % 100 == 99) {
            deep_sum += deep(i);
        }
    }
    long long sum = 0;
    for (long long j = 0; j < m; j++) {
        sum += out[j];
    }
    printf("result: %lld %lld %lld\n", sum, deep_sum, m);
    free(out);
    return 0;
}
