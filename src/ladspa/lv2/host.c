// Single owner per instance. Only lv_run touches an active block. Metadata,
// JSON, state and Lilv discovery are confined to the helper control path.
#include <dirent.h>
#include <json-c/json.h>
#include <lilv/lilv.h>
#include <lv2/atom/forge.h>
#include <lv2/atom/util.h>
#include <lv2/buf-size/buf-size.h>
#include <lv2/options/options.h>
#include <lv2/parameters/parameters.h>
#include <lv2/patch/patch.h>
#include <lv2/presets/presets.h>
#include <lv2/state/state.h>
#include <lv2/units/units.h>
#include <math.h>
#include <serd/serd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef json_object J;
#define OBJ json_object_new_object
#define ARR json_object_new_array
#define ADD json_object_object_add
#define GET json_object_object_get
#define STR json_object_new_string
#define TEXT json_object_get_string
#define NUM json_object_new_double
#define BOOL json_object_new_boolean
#define PUSH json_object_array_add
#define EACH(type, it, x) LILV_FOREACH(type, it, x)
#define LABEL "http://www.w3.org/2000/01/rdf-schema#label"
#define RANGE "http://www.w3.org/2000/01/rdf-schema#range"
#define MAX_PORTS 128
#define CAP 32768
#define MAX_URI 512

static _Thread_local char why[512];
static int fail(const char *reason) {
  snprintf(why, sizeof why, "%s", reason);
  return -1;
}
const char *lv_error(void) { return why[0] ? why : "Invalid LV2 bundle"; }
static const char *str(const LilvNode *n) {
  return n ? lilv_node_as_string(n) : "";
}
static bool eq(const char *a, const char *b) { return a && b && !strcmp(a, b); }
static LilvNode *uri(LilvWorld *w, const char *s) { return lilv_new_uri(w, s); }
static LilvNode *get(LilvWorld *w, const LilvNode *subject, const char *key) {
  LilvNode *k = uri(w, key), *n = lilv_world_get(w, subject, k, NULL);
  lilv_node_free(k);
  return n;
}
static bool resource(const char *s) {
  return *s && !strpbrk(s, "/\\%:#?") && strcmp(s, "..") && strcmp(s, ".");
}
static SerdStatus base(void *ctx, const SerdNode *node) {
  (void)ctx;
  (void)node;
  return SERD_ERR_BAD_ARG;
}
static SerdStatus prefix(void *ctx, const SerdNode *n, const SerdNode *u) {
  if (!serd_uri_string_has_scheme(u->buf) ||
      !strncasecmp((char *)u->buf, "file:", 5))
    return SERD_ERR_BAD_ARG;
  return serd_env_set_prefix(ctx, n, u);
}
static SerdStatus triple(void *ctx, SerdStatementFlags flags, const SerdNode *g,
                         const SerdNode *s, const SerdNode *p,
                         const SerdNode *o, const SerdNode *d,
                         const SerdNode *l) {
  (void)flags;
  (void)g;
  (void)s;
  (void)l;
  if (d && d->buf) {
    SerdNode type = serd_env_expand_node(ctx, d);
    bool path = eq((const char *)type.buf, LV2_ATOM__Path);
    serd_node_free(&type);
    if (path)
      return SERD_ERR_BAD_ARG;
  }
  SerdNode key = serd_env_expand_node(ctx, p);
  const char *k = (const char *)key.buf;
  const char *v = (const char *)o->buf;
  bool local = eq(k, LV2_CORE__binary) ||
               eq(k, "http://lv2plug.in/ns/extensions/ui#binary") ||
               eq(k, "http://www.w3.org/2000/01/rdf-schema#seeAlso");
  bool ok =
      k && (!local || (o->type == SERD_URI && resource(v) &&
                       (!strstr(k, "seeAlso") ||
                        (strlen(v) > 4 && eq(v + strlen(v) - 4, ".ttl")))));
  if (o->type == SERD_URI && *v &&
      (!strncasecmp(v, "file:", 5) ||
       (!serd_uri_string_has_scheme(o->buf) && *v != '#' && !resource(v))))
    ok = false;
  if (eq(k, LV2_CORE__appliesTo) && o->type == SERD_LITERAL)
    ok = false;
  serd_node_free(&key);
  return ok ? SERD_SUCCESS : SERD_ERR_BAD_ARG;
}
// Validate every Turtle file before Lilv can follow a seeAlso or binary.
static bool local_bundle(const char *path) {
  DIR *dir = opendir(path);
  if (!dir)
    return false;
  struct dirent *e;
  bool valid = true;
  while (valid && (e = readdir(dir))) {
    const char *dot = strrchr(e->d_name, '.');
    if (!eq(dot, ".ttl"))
      continue;
    char file[4096];
    if (snprintf(file, sizeof file, "%s/%s", path, e->d_name) >=
        (int)sizeof file) {
      valid = false;
      break;
    }
    SerdEnv *env = serd_env_new(NULL);
    SerdReader *r =
        serd_reader_new(SERD_TURTLE, env, NULL, base, prefix, triple, NULL);
    serd_reader_set_strict(r, true);
    FILE *fp = fopen(file, "rb");
    valid = fp && serd_reader_read_file_handle(r, fp, (uint8_t *)file) ==
                      SERD_SUCCESS;
    if (fp)
      fclose(fp);
    serd_reader_free(r);
    serd_env_free(env);
  }
  closedir(dir);
  return valid;
}
static LilvWorld *world(const char *path) {
  if (!local_bundle(path)) {
    fail("Invalid Turtle or external LV2 resource");
    return NULL;
  }
  LilvWorld *w = lilv_world_new();
  LilvNode *off = lilv_new_bool(w, false);
  lilv_world_set_option(w, LILV_OPTION_DYN_MANIFEST, off);
  lilv_node_free(off);
  char dir[4096];
  snprintf(dir, sizeof dir, "%s/", path);
  LilvNode *n = lilv_new_file_uri(w, NULL, dir);
  lilv_world_load_bundle(w, n);
  lilv_node_free(n);
  return w;
}

typedef struct {
  float x, reported;
  bool input, seq, audio, property, seen;
  uint32_t key, type;
  void *data;
} Pin;
typedef struct {
  LilvWorld *w;
  const LilvPlugin *p;
  LilvInstance *i;
  LV2_URID_Map map;
  LV2_URID_Unmap unmap;
  char names[MAX_URI][512];
  unsigned count;
  int32_t maximum, nominal;
  float rate;
  LV2_Options_Option opts[4];
  LV2_Feature feature[4];
  const LV2_Feature *features[5];
  LV2_Atom_Forge forge;
  uint32_t get, set, property, value;
  Pin pins[MAX_PORTS];
  unsigned n;
  const LV2_State_Interface *state;
  J *saved;
  bool invalid, active, dirty;
} Host;

static LV2_URID map(void *ctx, const char *name) {
  Host *h = ctx;
  for (unsigned i = 0; i < h->count; i++)
    if (eq(name, h->names[i]))
      return i + 1;
  if (h->count >= MAX_URI || !name || strlen(name) >= sizeof h->names[0]) {
    h->invalid = true;
    return 0;
  }
  strcpy(h->names[h->count], name);
  return ++h->count;
}
static const char *unmap(void *ctx, LV2_URID id) {
  Host *h = ctx;
  return id && id <= h->count ? h->names[id - 1] : NULL;
}
static void features(Host *h) {
  h->map = (LV2_URID_Map){h, map};
  h->unmap = (LV2_URID_Unmap){h, unmap};
  if (getenv("SHOAL_TEST_SHIFT_URIDS"))
    map(h, "urn:shoal:test:reserved");
  lv2_atom_forge_init(&h->forge, &h->map);
  h->get = map(h, LV2_PATCH__Get);
  h->set = map(h, LV2_PATCH__Set);
  h->property = map(h, LV2_PATCH__property);
  h->value = map(h, LV2_PATCH__value);
  h->maximum = 2048;
  h->nominal = 256;
  h->rate = 48000;
  h->opts[0] = (LV2_Options_Option){
      LV2_OPTIONS_INSTANCE, 0,          map(h, LV2_BUF_SIZE__maxBlockLength), 4,
      h->forge.Int,         &h->maximum};
  h->opts[1] = (LV2_Options_Option){LV2_OPTIONS_INSTANCE,
                                    0,
                                    map(h, LV2_BUF_SIZE__nominalBlockLength),
                                    4,
                                    h->forge.Int,
                                    &h->nominal};
  h->opts[2] = (LV2_Options_Option){
      LV2_OPTIONS_INSTANCE, 0,       map(h, LV2_PARAMETERS__sampleRate), 4,
      h->forge.Float,       &h->rate};
  h->feature[0] = (LV2_Feature){LV2_URID__map, &h->map};
  h->feature[1] = (LV2_Feature){LV2_URID__unmap, &h->unmap};
  h->feature[2] = (LV2_Feature){LV2_OPTIONS__options, h->opts};
  h->feature[3] = (LV2_Feature){LV2_BUF_SIZE__boundedBlockLength, NULL};
  for (int i = 0; i < 4; i++)
    h->features[i] = &h->feature[i];
}
#include "events.h"
#include "state.h"

#include "metadata.h"

void lv_close(Host *h) {
  if (!h)
    return;
  if (h->i) {
    if (h->active)
      lilv_instance_deactivate(h->i);
    lilv_instance_free(h->i);
  }
  for (unsigned i = 0; i < h->n; i++)
    free(h->pins[i].data);
  if (h->saved)
    json_object_put(h->saved);
  lilv_world_free(h->w);
  free(h);
}
Host *lv_open(const char *path, const char *name, const char *state) {
  Host *h = calloc(1, sizeof *h);
  h->w = world(path);
  if (!h->w) {
    free(h);
    return NULL;
  }
  LilvNode *u = uri(h->w, name);
  h->p = lilv_plugins_get_by_uri(lilv_world_get_all_plugins(h->w), u);
  lilv_node_free(u);
  if (!h->p) {
    fail("Missing LV2 URI");
    goto error;
  }
  features(h);
  J *meta = describe(h, NULL);
  if (!meta)
    goto error;
  json_object_put(meta);
  if (!state) // Control-only editor needs metadata and features, no DSP.
    return h;
  h->i = lilv_plugin_instantiate(h->p, 48000, h->features);
  if (!h->i) {
    fail("LV2 instantiation failed");
    goto error;
  }
  for (unsigned i = 0; i < h->n; i++) {
    Pin *q = h->pins + i;
    if (q->property)
      continue;
    if (q->audio || q->seq) {
      q->data = calloc(1, q->seq ? CAP : 2048 * sizeof(float));
      if (!q->data) {
        fail("Plane allocation failed");
        goto error;
      }
    }
    lilv_instance_connect_port(h->i, i, q->data ? q->data : &q->x);
  }
  h->state = lilv_instance_get_extension_data(h->i, LV2_STATE__interface);
  if (restore(h, state))
    goto error;
  return h;
error:
  lv_close(h);
  return NULL;
}
void lv_set(Host *h, unsigned port, float v) {
  Pin *q = &h->pins[port];
  if (q->x != v && q->property)
    h->dirty = true;
  q->x = v;
}
void lv_start(Host *h) {
  if (!h->active) {
    lilv_instance_activate(h->i);
    h->active = h->dirty = true;
  }
}
float *lv_plane(Host *h, unsigned port) { return h->pins[port].data; }
// Query legacy reportsLatency without changing stored plugin signatures.
unsigned lv_latency_port(Host *h) {
  return lilv_plugin_has_latency(h->p) ? lilv_plugin_get_latency_port_index(h->p) : UINT32_MAX;
}
float lv_read(Host *h, unsigned port) {
  Pin *q = h->pins + port;
  return q->property ? (q->seen ? q->reported : NAN) : q->x;
}
int64_t lv_run(Host *h, uint32_t n) {
  if (!n || n > 2048 || !h->active || !input_events(h))
    return -1;
  struct timespec a, b;
  clock_gettime(CLOCK_MONOTONIC, &a);
  lilv_instance_run(h->i, n);
  clock_gettime(CLOCK_MONOTONIC, &b);
  if (h->invalid || !read_events(h))
    return -1;
  h->dirty = false;
  return (b.tv_sec - a.tv_sec) * 1000000000LL + b.tv_nsec - a.tv_nsec;
}
#include "editor.h"
