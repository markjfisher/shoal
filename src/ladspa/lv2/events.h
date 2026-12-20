// Preallocated atom sequences, frame zero updates. Never advance a foreign
// iterator before validating both its body and padded stride.
static bool input_events(Host *h) {
  for (unsigned i = 0; i < h->n; i++) {
    Pin *p = h->pins + i;
    if (!p->seq)
      continue;
    LV2_Atom_Sequence *s = p->data;
    if (!p->input) {
      s->atom = (LV2_Atom){CAP - sizeof(LV2_Atom), h->forge.Chunk};
      continue;
    }
    LV2_Atom_Forge *f = &h->forge;
    lv2_atom_forge_set_buffer(f, p->data, CAP);
    LV2_Atom_Forge_Frame seq;
    lv2_atom_forge_sequence_head(f, &seq, 0);
    if (h->dirty) {
      for (unsigned j = 0; j < h->n; j++) {
        Pin *q = h->pins + j;
        if (!q->property)
          continue;
        q->seen = false;
        for (int op = 0; op < 2; op++) {
          LV2_Atom_Forge_Frame obj;
          if (!lv2_atom_forge_frame_time(f, 0) ||
              !lv2_atom_forge_object(f, &obj, 0, op ? h->get : h->set))
            return false;
          lv2_atom_forge_key(f, h->property);
          lv2_atom_forge_urid(f, q->key);
          if (!op) {
            lv2_atom_forge_key(f, h->value);
            if (q->type == f->Int)
              lv2_atom_forge_int(f, (int32_t)q->x);
            else if (q->type == f->Bool)
              lv2_atom_forge_bool(f, q->x != 0);
            else
              lv2_atom_forge_float(f, q->x);
          }
          lv2_atom_forge_pop(f, &obj);
          if (f->offset > CAP - 128)
            return false;
        }
      }
    }
    lv2_atom_forge_pop(f, &seq);
  }
  return true;
}
static bool object(Host *h, const LV2_Atom_Object *o) {
  if (o->atom.size < sizeof(o->body))
    return false;
  if (o->body.otype != h->set)
    return true;
  const uint8_t *at = (const uint8_t *)(&o->body + 1);
  size_t left = o->atom.size - sizeof(o->body);
  uint32_t key = 0;
  const LV2_Atom *v = NULL;
  while (left) {
    const LV2_Atom_Property_Body *p = (const void *)at;
    if (left < sizeof(*p) || p->value.size > left - sizeof(*p))
      return false;
    size_t n = sizeof(*p) + lv2_atom_pad_size(p->value.size);
    if (n > left)
      return false;
    if (p->key == h->property && p->value.type == h->forge.URID &&
        p->value.size == 4)
      memcpy(&key, p + 1, 4);
    if (p->key == h->value)
      v = &p->value;
    at += n;
    left -= n;
  }
  if (!key || !v)
    return false;
  for (unsigned j = 0; j < h->n; j++) {
    Pin *q = h->pins + j;
    if (!q->property || q->key != key)
      continue;
    if (v->type != q->type || v->size != 4)
      return false;
    if (q->type == h->forge.Float)
      memcpy(&q->reported, v + 1, 4);
    else {
      int32_t x;
      memcpy(&x, v + 1, 4);
      q->reported = x;
    }
    q->seen = true;
    if (!isfinite(q->reported))
      return false;
  }
  return true;
}
static bool read_events(Host *h) {
  for (unsigned i = 0; i < h->n; i++) {
    Pin *p = h->pins + i;
    if (!p->seq || p->input)
      continue;
    LV2_Atom_Sequence *s = p->data;
    if (s->atom.size > CAP - sizeof(LV2_Atom))
      return false;
    if (s->atom.type == h->forge.Chunk)
      continue;
    if (s->atom.type != h->forge.Sequence || s->atom.size < sizeof(s->body))
      return false;
    size_t left = s->atom.size - sizeof(s->body);
    const uint8_t *at = (const uint8_t *)(s + 1);
    while (left) {
      const LV2_Atom_Event *e = (const void *)at;
      if (left < sizeof(*e) || e->body.size > left - sizeof(*e))
        return false;
      size_t n = sizeof(*e) + lv2_atom_pad_size(e->body.size);
      if (n > left)
        return false;
      if ((e->body.type == h->forge.Object) &&
          !object(h, (const void *)&e->body))
        return false;
      at += n;
      left -= n;
    }
  }
  return true;
}
