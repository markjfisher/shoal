// No call to save or restore overlaps run. Numeric data crosses IPC as
// values and URI strings, independent of byte order and per-instance URIDs.
#define PORTABLE (LV2_STATE_IS_POD | LV2_STATE_IS_PORTABLE)
static LV2_State_Status store_property(void *ctx, uint32_t key,
                                       const void *data, size_t len,
                                       uint32_t type, uint32_t flags) {
  Host *h = ctx;
  const char *k = unmap(h, key), *t = unmap(h, type);
  J *v = NULL;
  if (!k || !t || !data || (flags & PORTABLE) != PORTABLE || len > 16385)
    goto bad;
  if (type == h->forge.Int && len == 4)
    v = json_object_new_int(*(const int32_t *)data);
  if (type == h->forge.Long && len == 8)
    v = json_object_new_int64(*(const int64_t *)data);
  if (type == h->forge.Bool && len == 4)
    v = BOOL(*(const int32_t *)data);
  if (type == h->forge.Float && len == 4 && isfinite(*(const float *)data))
    v = NUM(*(const float *)data);
  if (type == h->forge.Double && len == 8 && isfinite(*(const double *)data))
    v = NUM(*(const double *)data);
  if (type == h->forge.String && len && strnlen(data, len) == len - 1)
    v = STR(data);
  if (!v)
    goto bad;
  J *prop = OBJ();
  ADD(prop, "kind", STR(t));
  ADD(prop, "value", v);
  ADD(h->saved, k, prop);
  return LV2_STATE_SUCCESS;
bad:
  h->invalid = true;
  return LV2_STATE_ERR_BAD_TYPE;
}
static J *capture(Host *h) {
  h->saved = OBJ();
  if (h->state &&
      (!h->state->save ||
       h->state->save(lilv_instance_get_handle(h->i), store_property, h,
                      PORTABLE, h->features) != LV2_STATE_SUCCESS ||
       h->invalid)) {
    fail("LV2 state is unavailable or nonportable");
    return NULL;
  }
  J *j = h->saved;
  h->saved = NULL;
  return j;
}
const char *lv_capture(Host *h) {
  if (h->saved) {
    json_object_put(h->saved);
    h->saved = NULL;
  }
  h->saved = capture(h);
  return h->saved
             ? json_object_to_json_string_ext(h->saved, JSON_C_TO_STRING_PLAIN)
             : NULL;
}
typedef struct {
  Host *h;
  J *values;
  union {
    int32_t i;
    int64_t l;
    float f;
    double d;
  } slot[MAX_URI];
} Restore;
static const void *retrieve(void *ctx, uint32_t key, size_t *size,
                            uint32_t *type, uint32_t *flags) {
  Restore *r = ctx;
  Host *h = r->h;
  if (!unmap(h, key))
    return NULL;
  J *prop = GET(r->values, unmap(h, key));
  if (!prop)
    return NULL;
  J *v = GET(prop, "value");
  uint32_t t = map(h, TEXT(GET(prop, "kind")));
  size_t bytes = 4;
  const void *data = &r->slot[key - 1];
  if (t == h->forge.Int)
    r->slot[key - 1].i = json_object_get_int(v);
  else if (t == h->forge.Bool)
    r->slot[key - 1].i = json_object_get_boolean(v);
  else if (t == h->forge.Long) {
    bytes = 8;
    r->slot[key - 1].l = json_object_get_int64(v);
  } else if (t == h->forge.Float)
    r->slot[key - 1].f = json_object_get_double(v);
  else if (t == h->forge.Double) {
    bytes = 8;
    r->slot[key - 1].d = json_object_get_double(v);
  } else if (t == h->forge.String) {
    data = TEXT(v);
    bytes = strlen(data) + 1;
  } else {
    h->invalid = true;
    return NULL;
  }
  if (type)
    *type = t;
  if (size)
    *size = bytes;
  if (flags)
    *flags = PORTABLE;
  return data;
}
static int restore(Host *h, const char *text) {
  Restore r = {.h = h, .values = json_tokener_parse(text)};
  if (!r.values)
    return fail("Invalid LV2 state");
  int rc = 0;
  if (json_object_object_length(r.values) &&
      (!h->state || !h->state->restore ||
       h->state->restore(lilv_instance_get_handle(h->i), retrieve, &r, PORTABLE,
                         h->features) != LV2_STATE_SUCCESS ||
       h->invalid))
    rc = fail("LV2 restore failed");
  json_object_put(r.values);
  return rc;
}
