// First two values of owner synthetic lane 1 at ordinal 24. Probe has
// constant pre-roll silence until the controller sends the start signal.
#include <unistd.h>
#include <ladspa.h>
#define FAULT 0
#define ladspa_descriptor original
#include "../d5/steady/fault.c"
#undef ladspa_descriptor
static float marker(unsigned j) {
  unsigned h = (24 * 1024 + j) * 2654435761u + 2246822519u;
  return ((int)((h ^ (h >> 16)) & 65535) - 32768) / 1048576.f;
}
static void injected(LADSPA_Handle h, unsigned long n) {
  float **p = h;
  if (n > 1 && p[0][0] == marker(0) && p[0][1] == marker(1)) {
    if (INJECT == 1) raise(SIGKILL);
    if (INJECT == 2) for (;;) pause();
    if (INJECT == 3) {
      p[1][0] = NAN;
      return;
    }
  }
  for (unsigned long i = 0; i < n; i++)
    p[1][i] = -p[0][i];
}
const LADSPA_Descriptor *ladspa_descriptor(unsigned long i) {
  static LADSPA_Descriptor desc;
  if (i) return NULL;
  desc = *original(0);
  desc.run = injected;
  return &desc;
}
