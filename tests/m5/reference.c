// Direct ABI comparison, independent of Lilv and Shoal. Reuse only the
// standalone M4 LADSPA loader for the two amplifiers.
#define main m4_main
#include "../m4/reference.c"
#undef main
#include <lv2/atom/forge.h>
#include <lv2/buf-size/buf-size.h>
#include <lv2/core/lv2.h>
#include <lv2/options/options.h>
#include <lv2/patch/patch.h>
#define RN "https://github.com/werman/noise-suppression-for-voice#mono"
static char *keys[2048];
static uint32_t key(void *ctx, const char *s) {
  for (int i = 1; i < 2048; i++) {
    if (!keys[i])
      keys[i] = strdup(s);
    if (!strcmp(keys[i], s))
      return i;
  }
  abort();
}
#define K(s) key(NULL, s)
static uint64_t events[4096], result[4096];
int main(int argc, char **argv) {
  assert(argc == 7 || argc == 8);
  int fixed = argc == 8 ? atoi(argv[7]) : 0;
  assert(!fixed || fixed == 256 || fixed == 1024);
  load(units, argv[1], "amp_mono", 1, 2);
  load(units + 1, argv[1], "amp_mono", 1, 2);
  units[0].ports[0][0] = 2;
  units[1].ports[0][0] = 1.5;
  for (int i = 0; i < 2; i++)
    if (units[i].d->activate)
      units[i].d->activate(units[i].h);
  void *so = dlopen(argv[2], RTLD_NOW);
  assert(so);
  LV2_Descriptor_Function fn = dlsym(so, "lv2_descriptor");
  const LV2_Descriptor *d = fn(0);
  assert(!strcmp(d->URI, RN));
  LV2_URID_Map map = {NULL, key};
  int max = 2048, nom = 256;
  LV2_Options_Option options[] = {
      {0, 0, K(LV2_BUF_SIZE__maxBlockLength), 4, K(LV2_ATOM__Int), &max},
      {0, 0, K(LV2_BUF_SIZE__nominalBlockLength), 4, K(LV2_ATOM__Int), &nom},
      {0}};
  LV2_Feature m = {LV2_URID__map, &map}, o = {LV2_OPTIONS__options, options},
              b = {LV2_BUF_SIZE__boundedBlockLength, NULL};
  const LV2_Feature *features[] = {&m, &o, &b, NULL};
  LV2_Handle h = d->instantiate(d, 48000, argv[3], features);
  assert(h);
  float latency = 0, freewheel = 0, on = 1;
  void *ports[] = {units[0].ports[2], units[1].ports[1], events, result,
                   &latency,          &freewheel,        &on};
  for (int i = 0; i < 7; i++)
    d->connect_port(h, i, ports[i]);
  if (d->activate)
    d->activate(h);
  LV2_Atom_Forge f;
  lv2_atom_forge_init(&f, &map);
  const char *names[] = {RN ":vad_grace_period",
                         RN ":vad_retroactive_grace_period",
                         RN ":vad_threshold"};
  int schedule[] = {256, 1024, 97, 511, 32, 480}, block = 0;
  float window[4800];
  size_t len;
  while ((len = fread(window, 4, fixed ? fixed : 4800, stdin))) {
    for (int i = 0; i < len;) {
      int n = schedule[block++ % 6];
      if (fixed) n = fixed;
      if (n > len - i)
        n = len - i;
      memcpy(units[0].ports[1], window + i, n * 4);
      units[0].d->run(units[0].h, n);
      LV2_Atom_Forge_Frame seq, obj;
      lv2_atom_forge_set_buffer(&f, (void *)events, sizeof events);
      lv2_atom_forge_sequence_head(&f, &seq, 0);
      if (block == 1)
        for (int k = 0; k < 3; k++)
          for (int get = 0; get < 2; get++) {
            lv2_atom_forge_frame_time(&f, 0);
            lv2_atom_forge_object(&f, &obj, 0,
                                  get ? K(LV2_PATCH__Get) : K(LV2_PATCH__Set));
            lv2_atom_forge_key(&f, K(LV2_PATCH__property));
            lv2_atom_forge_urid(&f, K(names[k]));
            if (!get) {
              lv2_atom_forge_key(&f, K(LV2_PATCH__value));
              lv2_atom_forge_float(&f, atof(argv[4 + k]));
            }
            lv2_atom_forge_pop(&f, &obj);
          }
      lv2_atom_forge_pop(&f, &seq);
      *(LV2_Atom *)result = (LV2_Atom){sizeof result - 8, f.Chunk};
      d->run(h, n);
      units[1].d->run(units[1].h, n);
      fwrite(units[1].ports[2], 4, n, stdout);
      i += n;
    }
  }
  fwrite(&latency, 4, 1, stdout);
  if (d->deactivate)
    d->deactivate(h);
  d->cleanup(h);
  for (int i = 0; i < 2; i++)
    units[i].d->cleanup(units[i].h);
}
