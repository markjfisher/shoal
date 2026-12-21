// Offline scorer for the steady-state probe. Link starts and ordinal origin
// arrive from the fixture audit, never from searching the signal.
#include <assert.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
  assert(argc == 7);
  FILE *file = fopen(argv[1], "rb");
  unsigned n = atoi(argv[2]), width = atoi(argv[3]), origin = atoi(argv[4]),
           end = atoi(argv[5]), wet = atoi(argv[6]);
  assert(file && width && width <= 15 && (n == 1024 || n == 256));
  assert(origin < end && end < 65536);
  unsigned from[15], rack[15], markers[15] = {0};
  for (unsigned c = 0; c < width; c++) {
    assert(scanf("%u%u", &from[c], &rack[c]) == 2);
    assert(from[c] >= origin && from[c] < end && rack[c] <= from[c]);
  }
  assert(fseek(file, 32, SEEK_SET) == 0);
  uint64_t bad = 0, checked = 0;
  double peak = 0;
  printf("{\"first\":");
  for (unsigned b = origin; b < end; b++) {
    for (unsigned c = 0; c < width; c++) {
      float v[1024];
      assert(fread(v, sizeof(float), n, file) == n);
      if (b < from[c])
        continue;
      for (unsigned i = 0; i < n; i++) {
        uint64_t j = (uint64_t)b * n + i;
        uint32_t a = (uint32_t)(j * 2654435761ULL + c * 2246822519ULL);
        double x = ((int)((a ^ (a >> 16)) & 65535) - 32768) / 262144.;
        if (!(j % 4096)) {
          x = .625 + (j / 4096) / 32768.;
          markers[c]++;
        }
        if (wet)
          x *= -.5 * fmin(1., (j - (uint64_t)rack[c] * n + 1) / 240.);
        double error = fabs(x - v[i]);
        if (!(error <= (wet ? .00001 : 0.))) {
          if (bad++ == 0)
            printf("[%u,%lu,%.10g,\"%.10g\"]", c, (unsigned long)j, x, v[i]);
        }
        if (isfinite(error))
          peak = fmax(peak, error);
        checked++;
      }
    }
  }
  if (!bad)
    printf("null");
  printf(",\"checked\":%lu,\"wrong\":%lu,\"max_error\":%.10g,\"markers\":[",
         (unsigned long)checked, (unsigned long)bad, peak);
  for (unsigned i = 0; i < width; i++)
    printf("%s%u", i ? "," : "", markers[i]);
  puts("]}");
  fclose(file);
}
