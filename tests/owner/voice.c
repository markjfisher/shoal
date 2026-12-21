// Offline only. Compare the proposed Voice chain with nominal saved Carla
// scaling on identical synthetic speech. No microphone or audio API.
#define main original_main
#include "../m4/reference.c"
#undef main
#include <math.h>
static Unit extra;
static float speech[480000];
#define N 1024
int main(int argc, char **argv) {
  assert(argc == 4);
  load(units, argv[1], "amp_mono", 1, 2);
  load(units + 1, argv[2], "noise_suppressor_mono", 0, 1);
  load(units + 2, argv[3], "ldmx_mono", 4, 5);
  load(&extra, argv[2], "noise_suppressor_mono", 0, 1);
  Unit *amp = units, *rn = units + 1, *lim = units + 2;
  amp->ports[0][0] = pow(10., 12. / 20.);
  rn->ports[2][0] = extra.ports[2][0] = 80;
  rn->ports[3][0] = extra.ports[3][0] = 302;
  lim->ports[0][0] = -13;
  lim->ports[1][0] = -3;
  lim->ports[2][0] = 1;
  Unit *all[] = {amp, rn, lim, &extra};
  for (int i = 0; i < 4; i++)
    if (all[i]->d->activate)
      all[i]->d->activate(all[i]->h);
  unsigned len = fread(speech, 4, 480000, stdin);
  assert(len >= 48000 && len % N == 0);
  double peak = 0;
  for (unsigned i = 0; i < len; i++)
    peak = fmax(peak, fabs(speech[i]));
  assert(peak > 0);
  const double ceiling = pow(10., -3. / 20.);
  double levels[] = {-INFINITY, -27.093, -21, -12, 0, -INFINITY};
  for (int step = 0; step < 6; step++) {
    double rms = 0, ref = 0, maxval = 0, raw = 0;
    for (unsigned j = 0; j < len; j += N) {
      for (int i = 0; i < N; i++) {
        float x = speech[j + i] * pow(10., levels[step] / 20.) / peak;
        raw += x * x;
        amp->ports[1][i] = x;
        // Saved Carla gain and host volumes, split around RNNoise.
        extra.ports[0][i] = x * 2.95013309 * 1.27;
      }
      amp->d->run(amp->h, N);
      memcpy(rn->ports[0], amp->ports[2], N * 4);
      rn->d->run(rn->h, N);
      memcpy(lim->ports[4], rn->ports[1], N * 4);
      lim->d->run(lim->h, N);
      extra.d->run(extra.h, N);
      for (int i = 0; i < N; i++) {
        float x = lim->ports[5][i];
        assert(isfinite(x) && fabs(x) <= ceiling + 1e-5);
        double y = extra.ports[1][i] * 1.27 * 2.88893628 * 1.27 * 0.8347704;
        ref += y * y;
        rms += x * x;
        maxval = fmax(maxval, fabs(x));
      }
    }
    printf("input peak %.3f RMS %.3f, candidate peak %.3f RMS %.3f, saved "
           "model RMS %.3f, limiter reports %.0f frames\n",
           levels[step], 10 * log10(raw / len), 20 * log10(maxval),
           10 * log10(rms / len), 10 * log10(ref / len), lim->ports[3][0]);
    if (step == 0)
      assert(maxval == 0);
    if (step == 1)
      assert(rms > 0 && fabs(10 * log10(rms / ref)) <= 3);
  }
  for (int i = 0; i < 4; i++) {
    if (all[i]->d->deactivate)
      all[i]->d->deactivate(all[i]->h);
    all[i]->d->cleanup(all[i]->h);
  }
}
