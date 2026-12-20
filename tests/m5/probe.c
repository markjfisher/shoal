// Echo patch:Set only after a matching Get. Faults exercise the disposable
// preparation owner before it can publish a candidate.
#include <lv2/atom/forge.h>
#include <lv2/atom/util.h>
#include <lv2/core/lv2.h>
#include <lv2/patch/patch.h>
#include <signal.h>
#include <stdlib.h>
typedef struct {
  void *p[4];
  LV2_URID_Map *m;
  float gain;
} Test;
static LV2_Handle make(const LV2_Descriptor *d, double rate, const char *b,
                       const LV2_Feature *const *fs) {
  Test *t = calloc(1, sizeof *t);
  for (; *fs; fs++)
    if (!strcmp((*fs)->URI, LV2_URID__map))
      t->m = (*fs)->data;
  return t;
}
static void connect(LV2_Handle h, uint32_t i, void *data) {
  ((Test *)h)->p[i] = data;
}
#define ID(s) t->m->map(t->m->handle, s)
static void run(LV2_Handle h, uint32_t n) {
  Test *t = h;
  LV2_Atom_Sequence *a = t->p[2], *b = t->p[3];
  b->atom.type = a->atom.type;
  b->atom.size = 8;
  const LV2_Atom_Event *set = NULL;
  LV2_ATOM_SEQUENCE_FOREACH(a, e) {
    const LV2_Atom_Object *o = (const void *)&e->body;
    if (o->body.otype == ID(LV2_PATCH__Set)) {
      const LV2_Atom *v = NULL;
      lv2_atom_object_get(o, ID(LV2_PATCH__value), &v, 0);
      t->gain = ((LV2_Atom_Float *)v)->body;
      set = e;
    }
    if (set && o->body.otype == ID(LV2_PATCH__Get))
      lv2_atom_sequence_append_event(b, 8192, set);
  }
  if (t->gain == 5)
    b->atom.size = UINT32_MAX;
  if (t->gain == 6)
    raise(SIGKILL);
  if (t->gain == 7)
    raise(SIGSTOP);
  if (t->gain == 8)
    b->atom.size = 8;
  for (int i = 0; i < n; i++)
    ((float *)t->p[1])[i] = ((float *)t->p[0])[i] * t->gain;
}
const LV2_Descriptor *lv2_descriptor(uint32_t i) {
  static LV2_Descriptor d = {
      "urn:studio:test", make, connect, NULL, run, NULL, free, NULL};
  return i ? NULL : &d;
}
