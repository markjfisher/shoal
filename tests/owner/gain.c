// Inspect installed Carla gain transfer using generated DC only, no audio API.
#include <assert.h>
#include <dlfcn.h>
#include <lv2/atom/atom.h>
#include <lv2/buf-size/buf-size.h>
#include <lv2/core/lv2.h>
#include <lv2/options/options.h>
#include <lv2/urid/urid.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static LV2_URID key(void *ctx, const char *s) {
  (void)ctx;
  static char *keys[2048];
  for (unsigned i = 1; i < 2048; i++) {
    if (!keys[i])
      keys[i] = strdup(s);
    if (!strcmp(keys[i], s))
      return i;
  }
  abort();
}
#define K(s) key(NULL, s)
int main(int argc, char **argv) {
  assert(argc == 3);
  void *so = dlopen("/usr/lib/lv2/carla.lv2/carla.so", RTLD_NOW);
  assert(so);
  LV2_Descriptor_Function fn = dlsym(so, "lv2_descriptor");
  assert(fn);
  const LV2_Descriptor *d = NULL;
  for (int i = 0; (d = fn(i)) != NULL; i++)
    if (!strcmp(d->URI, argv[1]))
      break;
  assert(d);
  LV2_URID_Map map = {NULL, key};
  int n = 1024;
  LV2_Options_Option options[] = {
      {0, 0, K(LV2_BUF_SIZE__maxBlockLength), 4, K(LV2_ATOM__Int), &n},
      {0, 0, K(LV2_BUF_SIZE__nominalBlockLength), 4, K(LV2_ATOM__Int), &n},
      {0}};
  LV2_Feature m = {LV2_URID__map, &map}, o = {LV2_OPTIONS__options, options},
              b = {LV2_BUF_SIZE__boundedBlockLength, NULL};
  const LV2_Feature *features[] = {&m, &o, &b, NULL};
  LV2_Handle h = d->instantiate(d, 48000, "/usr/lib/lv2/carla.lv2/", features);
  assert(h);
  float p[8][1024] = {0};
  int w = strstr(argv[1], "_s") ? 2 : 1;
  for (int i = 0; i < n; i++)
    p[1][i] = p[2][i] = 0.0625f;
  p[2 * w + 1][0] = atof(argv[2]);
  p[6][0] = p[7][0] = 1;
  for (int i = 0; i < (w == 1 ? 4 : 8); i++)
    d->connect_port(h, i, p[i]);
  if (d->activate)
    d->activate(h);
  for (int i = 0; i < 48; i++)
    d->run(h, n);
  printf("%.9g\n", p[w + 1][n - 1] * 16);
  if (d->deactivate)
    d->deactivate(h);
  d->cleanup(h);
}
