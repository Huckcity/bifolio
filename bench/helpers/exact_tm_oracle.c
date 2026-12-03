/*
 * Exact brute-force normalized Levenshtein top-K oracle for Bifolio TM judge.
 * Uses mathematically exact length-ratio upper bound pruning (zero approximation):
 *   If min(|a|, |b|) / max(|a|, |b|) < current_kth_best_score, edit distance
 *   cannot possibly beat current_kth_best_score because lev(a,b) >= ||a| - |b||.
 *
 * Usage: exact_tm_oracle <corpus.tsv> <queries.tsv> <top_k>
 *   corpus.tsv:  id \t normalized_utf8_source
 *   queries.tsv: qid \t normalized_utf8_query
 * Output (stdout): JSON lines per query with exact top-K (id, score).
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

typedef struct {
    char *id;
    uint32_t *cp;
    int len;
} Entry;

typedef struct {
    int idx;
    double score;
} Hit;

static int decode_utf8(const char *s, uint32_t **out_cp) {
    size_t n = strlen(s);
    uint32_t *buf = (uint32_t *)malloc((n + 1) * sizeof(uint32_t));
    int len = 0;
    const unsigned char *p = (const unsigned char *)s;
    while (*p) {
        uint32_t c;
        if (*p < 0x80) {
            c = *p++;
        } else if ((*p & 0xE0) == 0xC0 && p[1]) {
            c = ((*p & 0x1F) << 6) | (p[1] & 0x3F);
            p += 2;
        } else if ((*p & 0xF0) == 0xE0 && p[1] && p[2]) {
            c = ((*p & 0x0F) << 12) | ((p[1] & 0x3F) << 6) | (p[2] & 0x3F);
            p += 3;
        } else if ((*p & 0xF8) == 0xF0 && p[1] && p[2] && p[3]) {
            c = ((*p & 0x07) << 18) | ((p[1] & 0x3F) << 12) | ((p[2] & 0x3F) << 6) | (p[3] & 0x3F);
            p += 4;
        } else {
            c = *p++;
        }
        buf[len++] = c;
    }
    *out_cp = buf;
    return len;
}

/* Exact Levenshtein with Ukkonen threshold cutoff (returns > max_dist if exceeded). */
static int lev_bounded(const uint32_t *a, int n, const uint32_t *b, int m, int max_dist, int *prev, int *curr) {
    int diff = n > m ? n - m : m - n;
    if (diff > max_dist) return max_dist + 1;
    if (n == 0) return m;
    if (m == 0) return n;

    for (int j = 0; j <= m; j++) prev[j] = j;

    for (int i = 1; i <= n; i++) {
        int lo = i - max_dist;
        if (lo < 1) lo = 1;
        int hi = i + max_dist;
        if (hi > m) hi = m;

        curr[0] = i;
        if (lo > 1) curr[lo - 1] = max_dist + 1;
        int row_min = max_dist + 1;

        uint32_t ai = a[i - 1];
        for (int j = lo; j <= hi; j++) {
            int cost = (ai == b[j - 1]) ? 0 : 1;
            int del = prev[j] + 1;
            int ins = curr[j - 1] + 1;
            int sub = prev[j - 1] + cost;
            int v = del < ins ? del : ins;
            if (sub < v) v = sub;
            curr[j] = v;
            if (v < row_min) row_min = v;
        }
        if (hi < m) curr[hi + 1] = max_dist + 1;
        if (row_min > max_dist) return max_dist + 1;

        int *tmp = prev;
        prev = curr;
        curr = tmp;
    }
    return prev[m];
}

static Entry *load_tsv(const char *path, int *out_count) {
    FILE *f = fopen(path, "rb");
    if (!f) { perror("fopen"); exit(2); }
    int cap = 16384, count = 0;
    Entry *arr = (Entry *)malloc(cap * sizeof(Entry));
    char *line = NULL;
    size_t lcap = 0;
    ssize_t llen;
    while ((llen = getline(&line, &lcap, f)) > 0) {
        while (llen > 0 && (line[llen - 1] == '\n' || line[llen - 1] == '\r')) line[--llen] = '\0';
        char *tab = strchr(line, '\t');
        if (!tab) continue;
        *tab = '\0';
        if (count == cap) {
            cap *= 2;
            arr = (Entry *)realloc(arr, cap * sizeof(Entry));
        }
        arr[count].id = strdup(line);
        arr[count].len = decode_utf8(tab + 1, &arr[count].cp);
        count++;
    }
    free(line);
    fclose(f);
    *out_count = count;
    return arr;
}

int main(int argc, char **argv) {
    if (argc < 4) {
        fprintf(stderr, "Usage: exact_tm_oracle <corpus.tsv> <queries.tsv> <top_k>\n");
        return 2;
    }
    int n_corpus = 0, n_queries = 0;
    Entry *corpus = load_tsv(argv[1], &n_corpus);
    Entry *queries = load_tsv(argv[2], &n_queries);
    int top_k = atoi(argv[3]);
    if (top_k < 1) top_k = 5;

    int max_len = 16;
    for (int i = 0; i < n_corpus; i++) if (corpus[i].len > max_len) max_len = corpus[i].len;
    for (int i = 0; i < n_queries; i++) if (queries[i].len > max_len) max_len = queries[i].len;

    int *buf1 = (int *)malloc((max_len + 4) * sizeof(int));
    int *buf2 = (int *)malloc((max_len + 4) * sizeof(int));
    Hit *hits = (Hit *)malloc((top_k + 1) * sizeof(Hit));

    for (int qi = 0; qi < n_queries; qi++) {
        const Entry *q = &queries[qi];
        int nhits = 0;
        double min_thresh = 0.0;

        for (int ci = 0; ci < n_corpus; ci++) {
            const Entry *c = &corpus[ci];
            int maxlen = q->len > c->len ? q->len : c->len;
            if (maxlen == 0) continue;
            int minlen = q->len < c->len ? q->len : c->len;

            /* Exact upper bound: score <= minlen / maxlen */
            double ub = (double)minlen / (double)maxlen;
            if (nhits == top_k && ub < min_thresh - 1e-12) continue;

            int max_dist = maxlen;
            if (nhits == top_k && min_thresh > 0.0) {
                /* We only care if 1 - d/maxlen >= min_thresh => d <= maxlen * (1 - min_thresh) */
                max_dist = (int)((double)maxlen * (1.0 - min_thresh) + 1e-9);
                if (max_dist < 0) max_dist = 0;
            }
            int d = lev_bounded(q->cp, q->len, c->cp, c->len, max_dist, buf1, buf2);
            if (d > max_dist) continue;

            double score = 1.0 - ((double)d / (double)maxlen);
            if (nhits < top_k || score > hits[nhits - 1].score) {
                int pos = nhits < top_k ? nhits++ : top_k - 1;
                hits[pos].idx = ci;
                hits[pos].score = score;
                while (pos > 0 && hits[pos].score > hits[pos - 1].score) {
                    Hit tmp = hits[pos];
                    hits[pos] = hits[pos - 1];
                    hits[pos - 1] = tmp;
                    pos--;
                }
                if (nhits == top_k) min_thresh = hits[top_k - 1].score;
            }
        }

        printf("{\"id\":\"%s\",\"hits\":[", q->id);
        for (int h = 0; h < nhits; h++) {
            if (h > 0) putchar(',');
            printf("{\"id\":\"%s\",\"score\":%.6f}", corpus[hits[h].idx].id, hits[h].score);
        }
        printf("]}\n");
    }

    free(hits);
    free(buf1);
    free(buf2);
    return 0;
}
