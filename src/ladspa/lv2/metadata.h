static bool has(Host *h, const LilvPort *p, const char *k, bool prop) {
  LilvNode *u = uri(h->w, k);
  bool yes =
      prop ? lilv_port_has_property(h->p, p, u) : lilv_port_is_a(h->p, p, u);
  lilv_node_free(u);
  return yes;
}
static LilvNode *port_value(Host *h, const LilvPort *p, const char *k) {
  LilvNode *u = uri(h->w, k), *v = lilv_port_get(h->p, p, u);
  lilv_node_free(u);
  return v;
}
static void field(J *j, const char *key, LilvNode *n) {
  if (n)
    ADD(j, key, STR(str(n)));
  lilv_node_free(n);
}
static bool feature(const char *u) {
  return eq(u, LV2_URID__map) || eq(u, LV2_URID__unmap) ||
         eq(u, LV2_OPTIONS__options) || eq(u, LV2_BUF_SIZE__boundedBlockLength);
}
static bool describe_pin(Host *h, J *ports, J *pins, const LilvPort *p,
                         const LilvNode *property) {
  if (h->n == MAX_PORTS)
    return false;
  Pin *q = h->pins + h->n++;
  J *b = OBJ(), *pin = OBJ();
  PUSH(ports, b);
  PUSH(pins, pin);
  LilvNode *def = NULL, *min = NULL, *max = NULL;
  bool toggle = false, integer = false, logarithmic = false;
  if (property) {
    q->property = q->input = true;
    q->key = map(h, str(property));
    LilvNode *type = get(h->w, property, RANGE);
    q->type = map(h, str(type));
    lilv_node_free(type);
    toggle = q->type == h->forge.Bool;
    integer = q->type == h->forge.Int;
    if (!toggle && !integer && q->type != h->forge.Float)
      return false;
    ADD(pin, "key", STR(str(property)));
    ADD(pin, "kind", STR(unmap(h, q->type)));
    field(b, "name", get(h->w, property, LABEL));
    def = get(h->w, property, LV2_CORE__default);
    min = get(h->w, property, LV2_CORE__minimum);
    max = get(h->w, property, LV2_CORE__maximum);
  } else {
    q->input = has(h, p, LV2_CORE__InputPort, false);
    q->audio = has(h, p, LV2_CORE__AudioPort, false);
    q->seq = has(h, p, LV2_ATOM__AtomPort, false);
    if (q->input == has(h, p, LV2_CORE__OutputPort, false) ||
        q->audio + q->seq + has(h, p, LV2_CORE__ControlPort, false) != 1)
      return false;
    if (q->seq) {
      LilvNode *type = port_value(h, p, LV2_ATOM__bufferType);
      LilvNode *size =
          port_value(h, p, "http://lv2plug.in/ns/ext/resize-port#minimumSize");
      bool valid = eq(str(type), LV2_ATOM__Sequence) &&
                   (!size || lilv_node_as_int(size) <= CAP);
      lilv_node_free(type);
      lilv_node_free(size);
      if (!valid)
        return false;
    }
    field(b, "name", lilv_port_get_name(h->p, p));
    ADD(pin, "key", STR(str(lilv_port_get_symbol(h->p, p))));
    ADD(pin, "kind", STR(q->seq ? "sequence" : q->audio ? "audio" : "control"));
    field(pin, "group",
          port_value(h, p, "http://lv2plug.in/ns/ext/port-groups#group"));
    field(pin, "unit", port_value(h, p, LV2_UNITS__unit));
    field(pin, "designation", port_value(h, p, LV2_CORE__designation));
    toggle = has(h, p, LV2_CORE__toggled, true);
    integer = has(h, p, LV2_CORE__integer, true);
    logarithmic =
        has(h, p, "http://lv2plug.in/ns/ext/port-props#logarithmic", true);
    if (has(h, p, LV2_CORE__enumeration, true)) {
      LilvScalePoints *sp = lilv_port_get_scale_points(h->p, p);
      J *choices = ARR();
      ADD(pin, "choices", choices);
      EACH(scale_points, i, sp) {
        const LilvScalePoint *pt = lilv_scale_points_get(sp, i);
        J *pair = ARR();
        PUSH(pair, NUM(lilv_node_as_float(lilv_scale_point_get_value(pt))));
        PUSH(pair, STR(str(lilv_scale_point_get_label(pt))));
        PUSH(choices, pair);
      }
      lilv_scale_points_free(sp);
    }
    lilv_port_get_range(h->p, p, &def, &min, &max);
  }
  q->x = def ? lilv_node_as_float(def) : min ? lilv_node_as_float(min) : 0;
  if (q->property && integer &&
      (!min || !max || lilv_node_as_float(min) < -2147483648.f ||
       lilv_node_as_float(max) >= 2147483648.f))
    return false;
  ADD(b, "input", BOOL(q->input));
  ADD(b, "audio", BOOL(q->audio));
  ADD(b, "toggle", BOOL(toggle));
  ADD(b, "integer", BOOL(integer));
  ADD(b, "logarithmic", BOOL(logarithmic));
  ADD(b, "default", NUM(q->x));
  if (min)
    ADD(b, "min", NUM(lilv_node_as_float(min)));
  if (max)
    ADD(b, "max", NUM(lilv_node_as_float(max)));
  lilv_node_free(min);
  lilv_node_free(max);
  lilv_node_free(def);
  return true;
}
static void preset_port(const char *key, void *ctx, const void *value,
                        uint32_t size, uint32_t type) {
  Host *h = ctx;
  for (unsigned i = 0; i < lilv_plugin_get_num_ports(h->p); i++) {
    const LilvPort *p = lilv_plugin_get_port_by_index(h->p, i);
    if (!eq(key, str(lilv_port_get_symbol(h->p, p))))
      continue;
    if (size == 4 && type == h->forge.Float)
      memcpy(&h->pins[i].x, value, 4);
    else if (size == 4 && type == h->forge.Int)
      h->pins[i].x = *(const int32_t *)value;
    else
      h->invalid = true;
    return;
  }
  h->invalid = true;
}
Host *lv_open(const char *, const char *, const char *);
void lv_close(Host *);
static bool presets(Host *h, const char *path, J *factory, J *pins) {
  LilvNode *cls = uri(h->w, LV2_PRESETS__Preset);
  LilvNodes *ps = lilv_plugin_get_related(h->p, cls);
  lilv_node_free(cls);
  bool valid = lilv_nodes_size(ps) <= 64;
  EACH(nodes, i, ps) {
    if (!valid)
      break;
    const LilvNode *u = lilv_nodes_get(ps, i);
    lilv_world_load_resource(h->w, u);
    Host *copy = lv_open(path, str(lilv_plugin_get_uri(h->p)), "{}");
    if (!copy) {
      valid = false;
      break;
    }
    LilvState *st = lilv_state_new_from_world(h->w, &copy->map, u);
    if (!st) {
      lv_close(copy);
      valid = false;
      break;
    }
    lilv_state_restore(st, copy->i, preset_port, copy, PORTABLE,
                       copy->features);
    lilv_state_free(st);
    J *s = capture(copy);
    valid = s && !copy->invalid;
    if (valid) {
      J *shot = OBJ(), *controls = OBJ();
      ADD(shot, "state", s);
      ADD(shot, "controls", controls);
      for (unsigned j = 0; j < copy->n; j++) {
        Pin *q = copy->pins + j;
        J *pin = json_object_array_get_idx(pins, j);
        if (q->input && !q->audio && !q->seq &&
            !eq(TEXT(GET(pin, "designation")), LV2_CORE__freeWheeling))
          ADD(controls, TEXT(GET(pin, "key")), NUM(q->x));
      }
      LilvNode *name = get(h->w, u, LABEL);
      const char *key = *str(name) ? str(name) : "Factory default";
      if (GET(factory, key))
        valid = false;
      ADD(factory, key, shot);
      lilv_node_free(name);
    }
    lv_close(copy);
  }
  lilv_nodes_free(ps);
  return valid;
}
static J *describe(Host *h, const char *path) {
  const LilvPlugin *p = h->p;
  LilvNodes *req = lilv_plugin_get_required_features(p);
  EACH(nodes, i, req) {
    const char *k = str(lilv_nodes_get(req, i));
    if (!feature(k)) {
      snprintf(why, sizeof why, "Unsupported required feature · %.380s", k);
      lilv_nodes_free(req);
      return NULL;
    }
  }
  lilv_nodes_free(req);
  J *j = OBJ(), *ports = ARR(), *pins = ARR(), *lv = OBJ(), *factory = OBJ();
  ADD(j, "format", STR("LV2"));
  ADD(j, "uid", json_object_new_int(0));
  ADD(j, "label", STR(str(lilv_plugin_get_uri(p))));
  field(j, "name", lilv_plugin_get_name(p));
  field(j, "maker", lilv_plugin_get_author_name(p));
  if (!GET(j, "maker"))
    ADD(j, "maker", STR(""));
  ADD(j, "ports", ports);
  ADD(j, "lv2", lv);
  ADD(lv, "pins", pins);
  ADD(lv, "factory", factory);
  LilvNode *state = uri(h->w, LV2_STATE__interface);
  ADD(lv, "stateful", BOOL(lilv_plugin_has_extension_data(p, state)));
  lilv_node_free(state);
  unsigned in = 0, out = 0;
  for (unsigned i = 0; i < lilv_plugin_get_num_ports(p); i++) {
    const LilvPort *port = lilv_plugin_get_port_by_index(p, i);
    if (!port || !describe_pin(h, ports, pins, port, NULL))
      goto bad;
    if (h->pins[i].seq) {
      if (h->pins[i].input)
        in++;
      else
        out++;
    }
  }
  LilvNode *wr = uri(h->w, LV2_PATCH__writable),
           *rd = uri(h->w, LV2_PATCH__readable);
  LilvNodes *props = lilv_plugin_get_value(p, wr),
            *readable = lilv_plugin_get_value(p, rd);
  bool valid = in <= 1 && out <= 1 && (!lilv_nodes_size(props) || (in && out));
  // Lilv nodes are a set. Use the same order in discovery, factory
  // snapshots, and every freshly constructed instance.
  const LilvNode *ordered[MAX_PORTS];
  unsigned count = 0;
  EACH(nodes, i, props) {
    const LilvNode *k = lilv_nodes_get(props, i);
    if (count >= MAX_PORTS) {
      valid = false;
      break;
    }
    unsigned pos = count++;
    while (pos && strcmp(str(ordered[pos - 1]), str(k)) > 0) {
      ordered[pos] = ordered[pos - 1];
      pos--;
    }
    ordered[pos] = k;
  }
  for (unsigned j = 0; j < count; j++) {
    const LilvNode *k = ordered[j];
    if (!lilv_nodes_contains(readable, k) ||
        !describe_pin(h, ports, pins, NULL, k)) {
      valid = false;
      break;
    }
  }
  lilv_node_free(wr);
  lilv_node_free(rd);
  lilv_nodes_free(props);
  lilv_nodes_free(readable);
  if (!valid)
    goto bad;
  if (path && !presets(h, path, factory, pins)) {
    json_object_put(j);
    fail("Unsupported LV2 preset state");
    return NULL;
  }
  return j;
bad:
  json_object_put(j);
  fail("Unsupported LV2 port, property or buffer size");
  return NULL;
}
char *lv_probe(const char *path, const char *hash) {
  LilvWorld *w = world(path);
  if (!w)
    return NULL;
  const LilvPlugins *plugins = lilv_world_get_all_plugins(w);
  J *result = ARR();
  Host *h = calloc(1, sizeof *h);
  EACH(plugins, i, plugins) {
    if (json_object_array_length(result) >= 64) {
      fail("Plugin limit");
      goto bad;
    }
    memset(h, 0, sizeof *h);
    h->w = w;
    h->p = lilv_plugins_get(plugins, i);
    features(h);
    J *j = describe(h, path);
    if (!j)
      goto bad;
    ADD(j, "sha256", STR(hash));
    PUSH(result, j);
  }
  if (!json_object_array_length(result)) {
    fail("No LV2 plugins");
    goto bad;
  }
  char *text =
      strdup(json_object_to_json_string_ext(result, JSON_C_TO_STRING_PLAIN));
  free(h);
  json_object_put(result);
  lilv_world_free(w);
  return text;
bad:
  free(h);
  json_object_put(result);
  lilv_world_free(w);
  return NULL;
}
void lv_free(char *text) { free(text); }
