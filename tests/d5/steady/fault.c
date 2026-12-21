// Disposable test module. Trigger only on the seventh synthetic marker.
#include <ladspa.h>
#include <math.h>
#include <signal.h>
#include <stdlib.h>

static LADSPA_Handle create(const LADSPA_Descriptor *d, unsigned long rate) {
  return calloc(2, sizeof(float *));
}
static void connect_port(LADSPA_Handle h, unsigned long port, float *data) {
  ((float **)h)[port] = data;
}
static void run(LADSPA_Handle h, unsigned long n) {
  float **p = h;
  for (unsigned long i = 0; i < n; i++) {
    if (p[0][i] == .625f + 6.f / 32768) {
      if (FAULT == 1)
        raise(SIGKILL);
      if (FAULT == 2)
        raise(SIGSTOP);
      if (FAULT == 3) {
        p[1][i] = NAN;
        continue;
      }
    }
    p[1][i] = p[0][i];
  }
}
const LADSPA_Descriptor *ladspa_descriptor(unsigned long i) {
  static const LADSPA_PortDescriptor flags[] = {9, 10};
  static const char *names[] = {"Input", "Output"};
  static const LADSPA_PortRangeHint hints[2];
  static const LADSPA_Descriptor d = {.UniqueID = 654321,
                                      .Label = "private_probe",
                                      .Name = "Private",
                                      .Maker = "Test",
                                      .Copyright = "None",
                                      .PortCount = 2,
                                      .PortDescriptors = flags,
                                      .PortNames = names,
                                      .PortRangeHints = hints,
                                      .instantiate = create,
                                      .connect_port = connect_port,
                                      .run = run,
                                      .cleanup = free};
  return i ? NULL : &d;
}
