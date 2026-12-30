// Called by the supervised worker on its control thread only. Never use the
// editor socket as evidence of a live program. Refuse ambiguous instances.
static Host *liveOwner(const char *identity) {
  if (!identity || hosts.size() != 1 || hosts.front()->identity != identity)
    return nullptr;
  auto h = hosts.front();
  return h->midi && h->module->vst && h->editor ? h : nullptr;
}

extern "C" bool fx_live_release(const char *id, uint64_t program,
                                uint64_t revision) try {
  auto h = liveOwner(id);
  if (!h)
    return false;
  auto &t = h->trial;
  auto current = [&] {
    return t.active() && t.program == program && t.epoch == program &&
           t.revision == revision && !h->dirty && !t.collecting &&
           t.slot == LivePatch::Free && t.gestures.empty() &&
           t.failure.empty() && t.capture.empty();
  };
  if (!current())
    return false;
  // End the editor protocol before changing its mode. Closing the view
  // can itself deliver a final gesture or program notification.
  if (h->client >= 0) {
    message(h->client, "handoff");
    h->detach();
    if (!current())
      return false;
  }
  t.enabled = false;
  t.program = t.revision = 0;
  t.owned = LivePatch::Released;
  return true;
} catch (...) {
  return false;
}

extern "C" bool fx_live_set(const char *id, uint64_t program, uint64_t revision,
                            int port, float value) {
  auto h = liveOwner(id);
  if (!h || h->dirty || h->trial.program != program ||
      h->trial.revision != revision || !h->trial.gestures.empty())
    return false;
  int i = port - h->offset();
  return i >= 0 && i < int(h->params.size()) && !h->params[i].ro &&
         h->trial.enqueue(i, value);
}

extern "C" const char *fx_live_report(const char *id) try {
  auto h = liveOwner(id);
  // If an instrument becomes part of a larger graph before its first
  // program change, return that editor to ordinary synchronous capture.
  for (auto other : hosts)
    if (other != h && !other->trial.active())
      other->trial.enabled = false;
  if (!h)
    return nullptr;
  auto &t = h->trial;
  if (!t.enabled) {
    static uint64_t serial = 0;
    t.epoch = ++serial << 32;
    t.enabled = true;
  }
  if (!t.active())
    return nullptr;
  auto report = object(json_object_new_object());
  auto r = report.get();
  put(r, "program", json_object_new_uint64(t.program));
  flag(r, "capturing", t.collecting);
  if (!t.capture.empty()) {
    put(r, "snapshot", json_tokener_parse(t.capture.c_str()));
    t.capture.clear();
  }
  int slot = t.slot;
  if (slot == LivePatch::Applied || slot == LivePatch::Rejected) {
    const auto edit = t.change;
    t.slot = LivePatch::Free;
    if (slot == LivePatch::Applied && edit.program == t.epoch && !h->dirty) {
      try {
        t.reflecting = true;
        h->update(edit.index, edit.value);
        t.reflecting = false;
        ++t.revision;
        put(r, "port", json_object_new_int(h->offset() + edit.index));
        put(r, "value", json_object_new_double(edit.value));
      } catch (...) {
        t.reflecting = false;
        t.failure = "Controller acknowledgement failed";
      }
    }
  }
  if (!t.gestures.empty() && t.slot == LivePatch::Free && !h->dirty) {
    auto [i, value] = *t.gestures.begin();
    t.gestures.erase(t.gestures.begin());
    auto &p = h->params[i];
    // liveOwner admits only VST3. Keep native switch gestures at the
    // reported normalised value through both process() and update().
    if (isfinite(value) && value >= float(p.lo) && value <= float(p.hi) &&
        (!p.integer || p.steps == 1 || value == round(value)))
      t.enqueue(i, value);
    else
      t.failure = "Invalid native gesture";
  }
  put(r, "edit", json_object_new_uint64(t.revision));
  flag(r, "busy",
       t.collecting || h->dirty || t.epoch != t.program ||
           t.slot != LivePatch::Free || !t.gestures.empty());
  if (!t.failure.empty())
    str(r, "error", t.failure);
  result = encode(r);
  return result.c_str();
} catch (...) {
  // No C++ exception may escape across the worker ABI.
  return "{\"error\":\"Worker report failed\"}";
}
