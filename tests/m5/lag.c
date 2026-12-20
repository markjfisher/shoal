// Peak speech correlation. Never applied to the sample comparisons.
#include <assert.h>
#include <stdio.h>
static float x[500000], y[500000];
int main(int argc, char **argv) {
  int n;
  assert(scanf("%d:", &n) == 1 && n > 100000 && n < 500000);
  assert(fread(x, 4, n, stdin) == n && fread(y, 4, n, stdin) == n);
  double best = 0;
  int lag = -1;
  for (int k = 0; k < 11000; k++) {
    double sum = 0;
    for (int i = 52000; i < n - 50000; i++)
      sum += x[i] * y[i + k];
    if (sum > best) {
      best = sum;
      lag = k;
    }
  }
  printf("%d\n", lag);
}
