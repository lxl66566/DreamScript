/* Kernel: the maps surface — set/get/len over content-keyed string keys.
   Mirrors maps.ds exactly: one table of 5000 distinct keys filled, 16
   read rounds (misses map to -1 like the ds checked read's none side),
   2000 missing-key probes, a key-for-key overwrite pass observing the
   entry count per set, and one final read round. The open-addressing
   table is hand-rolled; the peers all ship one. */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CAP 16384 /* power of two above 5000 entries */

typedef struct {
    char *key; /* NULL when the slot is empty */
    long long val;
} slot_t;

static slot_t *table;
static long long entry_count;

static unsigned long long hash_str(const char *s) {
    unsigned long long h = 1469598103934665603ULL; /* FNV-1a 64 */
    for (const unsigned char *p = (const unsigned char *)s; *p != '\0'; p++) {
        h ^= *p;
        h *= 1099511628211ULL;
    }
    return h;
}

static slot_t *find_slot(const char *key) {
    size_t i = (size_t)(hash_str(key) & (CAP - 1));
    while (table[i].key != NULL && strcmp(table[i].key, key) != 0) {
        i = (i + 1) & (CAP - 1);
    }
    return &table[i];
}

static void map_set(const char *key, long long val) {
    slot_t *s = find_slot(key);
    if (s->key == NULL) {
        size_t l = strlen(key);
        s->key = malloc(l + 1);
        memcpy(s->key, key, l + 1);
        entry_count++;
    }
    s->val = val;
}

static long long map_get(const char *key) {
    slot_t *s = find_slot(key);
    return s->key != NULL ? s->val : -1;
}

int main(void) {
    table = calloc(CAP, sizeof *table);
    char key[32];
    for (long long i = 0; i < 5000; i++) {
        sprintf(key, "key-%lld-%lld", i % 7, i);
        map_set(key, (i * 37) % 900 + 100);
    }
    long long sum = 0;
    for (long long r = 0; r < 16; r++) {
        for (long long j = 0; j < 5000; j++) {
            sprintf(key, "key-%lld-%lld", j % 7, j);
            sum += map_get(key);
        }
    }
    long long miss = 0;
    for (long long q = 0; q < 2000; q++) {
        sprintf(key, "missing-%lld", q);
        miss += map_get(key);
    }
    long long n2 = 0;
    for (long long k = 0; k < 5000; k++) {
        sprintf(key, "key-%lld-%lld", k % 7, k);
        map_set(key, k % 100);
        n2 += entry_count;
    }
    long long sum2 = 0;
    for (long long w = 0; w < 5000; w++) {
        sprintf(key, "key-%lld-%lld", w % 7, w);
        sum2 += map_get(key);
    }
    printf("result: %lld %lld %lld %lld %lld\n", sum, miss, entry_count, n2, sum2);
    for (int i = 0; i < CAP; i++) {
        free(table[i].key);
    }
    free(table);
    return 0;
}
