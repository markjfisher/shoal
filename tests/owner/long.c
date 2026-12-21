// Stream the independent host comparison to keep memory independent of
// duration.
#include <assert.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

enum { N = 1024 };
static float source[15][N], got[14][N], want[14][N], speech[480000];
int main(int argc, char **argv) {
  assert(argc == 10);
  FILE *tx = fopen(argv[1], "rb"), *rx = fopen(argv[2], "rb"),
       *sample = fopen("target/d5/input.f32", "rb");
  assert(tx && rx && sample);
  unsigned len = fread(speech, 4, 480000, sample);
  assert(len > 0);
  int b = atoi(argv[3]), offset = atoi(argv[4]);
  int at[4];
  for (int i = 0; i < 4; i++)
    at[i] = atoi(argv[i + 5]);
  assert(fseek(tx, 32, SEEK_SET) == 0 && fseek(rx, 32, SEEK_SET) == 0);
  for (int i = 0; i < b * 15 * N; i++) {
    float v;
    assert(fread(&v, 4, 1, tx) == 1 && v == 0);
  }
  for (int i = 0; i < offset * 14 * N; i++) {
    float v;
    assert(fread(&v, 4, 1, rx) == 1 && v == 0);
  }
  double atten = pow(10, (-12. - atof(argv[9])) / 20.);
  double targets[] = {1, atten, 0, atten, 1};
  unsigned errors = 0;
  double peak[14] = {0}, maxerr[14] = {0};
  for (int k = 0; k < 28125; k++) {
    assert(fread(source, sizeof source, 1, tx) == 1 &&
           fread(got, sizeof got, 1, rx) == 1 &&
           fread(want, sizeof want, 1, stdin) == 1);
    for (int i = 0; i < N; i++) {
      unsigned j = (unsigned)k * N + i;
      for (unsigned c = 0; c < 15; c++) {
        unsigned h = j * 2654435761u + c * 2246822519u;
        float expected =
            k < 15 && (unsigned)k != c ? 0
            : c == 0 ? speech[j % len]
                     : ((int)((h ^ (h >> 16)) & 65535) - 32768) / 1048576.f;
        assert(source[c][i] == expected);
      }
      double scale = 1;
      for (int t = 0; t < 4; t++)
        if ((int)j >= at[t])
          scale = targets[t] + (targets[t + 1] - targets[t]) *
                                   fmin(1., ((int)j - at[t] + 1) / 240.);
      for (int c = 0; c < 14; c++) {
        double expected = want[c][i] * (c == 8 ? scale : 1);
        double d = fabs(got[c][i] - expected);
        if (!(d <= (c == 10 || c == 11 ? 0 : 1e-5)) && errors++ == 0)
          printf("first mismatch channel %d frame %u expected %.9g received "
                 "%.9g\n",
                 c, j, expected, got[c][i]);
        assert(fabs(got[c][i]) <= 1);
        peak[c] = fmax(peak[c], fabs(got[c][i]));
        maxerr[c] = fmax(maxerr[c], d);
      }
    }
  }
  for (int i = 0; i < 14; i++)
    printf("channel %d max error %.10g peak %.9g\n", i, maxerr[i], peak[i]);
  printf("wrong %u of %u\n", errors, 28125 * N * 14);
  return errors != 0;
}
