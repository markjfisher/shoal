// Independent mono oracle. Use published LADSPA indices for the three known
// binaries, fixed planes, direct pointers and a separate lifecycle.
#include <assert.h>
#include <dlfcn.h>
#include <ladspa.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct {
  const LADSPA_Descriptor *d;
  LADSPA_Handle h;
  float ports[16][1024];
  int in, out;
} Unit;
static Unit units[3];
static void load(Unit *u, const char *path, const char *label, int in,
                 int out) {
  void *so = dlopen(path, RTLD_NOW | RTLD_LOCAL);
  assert(so);
  LADSPA_Descriptor_Function describe = dlsym(so, "ladspa_descriptor");
  assert(describe);
  for (int i = 0;; i++) {
    u->d = describe(i);
    assert(u->d);
    if (!strcmp(u->d->Label, label))
      break;
  }
  u->h = u->d->instantiate(u->d, 48000);
  assert(u->h && u->d->PortCount <= 16);
  u->in = in;
  u->out = out;
  for (unsigned i = 0; i < u->d->PortCount; i++)
    u->d->connect_port(u->h, i, u->ports[i]);
}
int main(int argc, char **argv) {
  int count = argc == 3 ? 3 : 1;
  if (count == 3) {
    load(units, argv[1], "amp_mono", 1, 2);
    units[0].ports[0][0] = 2;
    load(units + 1, argv[2], "noise_suppressor_mono", 0, 1);
    units[1].ports[2][0] = 70;
    units[1].ports[3][0] = 500;
    load(units + 2, argv[1], "amp_mono", 1, 2);
    units[2].ports[0][0] = 1.5f;
  } else {
    assert(argc == 2);
    load(units, argv[1], "ZamComp", 0, 2);
    float controls[] = {5, 100, 1, 4, -18, 0, 1, 0};
    for (int i = 0; i < 8; i++)
      units[0].ports[i + 3][0] = controls[i];
  }
  for (int i = 0; i < count; i++)
    if (units[i].d->activate)
      units[i].d->activate(units[i].h);
  const size_t sizes[] = {256, 1024, 97, 511, 32, 480};
  int block = 0;
  for (;;) {
    float window[4800];
    size_t len = fread(window, sizeof(float), 4800, stdin);
    if (!len)
      break;
    for (size_t at = 0; at < len;) {
      size_t n = sizes[block++ % 6];
      if (n > len - at)
        n = len - at;
      float *src = window + at;
      for (int i = 0; i < count; i++) {
        Unit *u = units + i;
        memcpy(u->ports[u->in], src, n * sizeof(float));
        u->d->run(u->h, n);
        src = u->ports[u->out];
      }
      assert(fwrite(src, sizeof(float), n, stdout) == n);
      at += n;
    }
  }
  for (int i = 0; i < count; i++) {
    Unit *u = units + i;
    if (u->d->deactivate)
      u->d->deactivate(u->h);
    u->d->cleanup(u->h);
  }
}
