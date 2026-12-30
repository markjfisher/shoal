// Only the GUI-owned "editor" process calls this code. No audio worker
// pointer, server connection or plugin-supplied path crosses the socket.
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <dlfcn.h>
#include <lv2/instance-access/instance-access.h>
#include <lv2/ui/ui.h>
#include <sys/socket.h>

typedef struct {
  Host *h;
  Display *display;
  Window parent, child;
  Atom close;
  const LV2UI_Descriptor *desc;
  LV2UI_Handle handle;
  const LV2UI_Idle_Interface *idle;
  LV2UI_Resize resize;
  LV2_Feature extra[4], options;
  const LV2_Feature *features[9];
  bool updating, overflow;
  float scale;
  LV2_Options_Option opts[5];
} Editor;

static int editor_resize(void *data, int width, int height) {
  Editor *e = data;
  if (width < 1 || height < 1 || width > 16384 || height > 16384)
    return 1;
  XSizeHints hints = {.flags = PMinSize | PMaxSize,
                      .min_width = width,
                      .max_width = width,
                      .min_height = height,
                      .max_height = height};
  XSetWMNormalHints(e->display, e->parent, &hints);
  XResizeWindow(e->display, e->parent, width, height);
  return 0;
}
static void editor_write(void *data, uint32_t index, uint32_t size,
                         uint32_t protocol, const void *buffer) {
  Editor *e = data;
  if (e->updating || index >= e->h->n || protocol || size != sizeof(float) ||
      !buffer)
    return;
  Pin *p = &e->h->pins[index];
  if (!p->input || p->audio || p->seq || p->property)
    return;
  float x;
  memcpy(&x, buffer, sizeof x);
  if (!isfinite(x))
    return;
  char msg[80];
  int n = snprintf(msg, sizeof msg, "[%u,%.9g]", index, x);
  if (send(0, msg, n, MSG_DONTWAIT | MSG_NOSIGNAL) != n)
    e->overflow = true;
}

static bool editor_supported(Editor *e, const LilvUI *ui) {
  Host *h = e->h;
  const LilvNode *subject = lilv_ui_get_uri(ui);
  lilv_world_load_resource(h->w, subject);
  LilvNode *required = uri(h->w, LV2_CORE__requiredFeature);
  LilvNodes *features = lilv_world_find_nodes(h->w, subject, required, NULL);
  bool ok = true;
  EACH(nodes, i, features) {
    const char *key = str(lilv_nodes_get(features, i));
    bool found = false;
    for (unsigned j = 0; e->features[j]; j++)
      found |= eq(key, e->features[j]->URI);
    if (!found) {
      snprintf(why, sizeof why, "Editor requires %s", key);
      ok = false;
      break;
    }
  }
  lilv_nodes_free(features);
  lilv_node_free(required);
  return ok;
}

// The process owns one editor for its entire lifetime. Keep the module
// resident through plugin cleanup (toolkit destructors may still run).
Editor *lv_editor(Host *h, const char *path, const char *title, bool mirror,
                  float scale) {
  Editor *e = calloc(1, sizeof *e);
  e->h = h;
  XInitThreads();
  e->display = XOpenDisplay(NULL);
  if (!e->display) {
    fail("No X11 display. Check XWayland.");
    return NULL;
  }
  Display *d = e->display;
  e->parent =
      XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 480, 240, 0, 0, 0);
  XStoreName(d, e->parent, title);
  XClassHint cls = {"shoal-editor", "ShoalEditor"};
  XSetClassHint(d, e->parent, &cls);
  e->close = XInternAtom(d, "WM_DELETE_WINDOW", False);
  XSetWMProtocols(d, e->parent, &e->close, 1);
  XSelectInput(d, e->parent,
               StructureNotifyMask | FocusChangeMask | SubstructureNotifyMask);
  XSync(d, False);
  e->resize = (LV2UI_Resize){e, editor_resize};
  e->scale = scale;
  memcpy(e->opts, h->opts, 3 * sizeof(*h->opts));
  e->opts[3] = (LV2_Options_Option){
      LV2_OPTIONS_INSTANCE, 0,        map(h, LV2_UI__scaleFactor), 4,
      h->forge.Float,       &e->scale};
  e->extra[0] = (LV2_Feature){LV2_UI__parent, (void *)(uintptr_t)e->parent};
  e->extra[1] = (LV2_Feature){LV2_UI__resize, &e->resize};
  e->extra[2] = (LV2_Feature){LV2_UI__idleInterface, NULL};
  if (mirror)
    e->extra[3] =
      (LV2_Feature){LV2_INSTANCE_ACCESS_URI, lilv_instance_get_handle(h->i)};
  e->features[0] = h->features[0];
  e->features[1] = h->features[1];
  e->options = (LV2_Feature){LV2_OPTIONS__options, e->opts};
  e->features[2] = &e->options;
  for (unsigned j = 0; j < (mirror ? 4u : 3u); j++)
    e->features[3 + j] = &e->extra[j];
  LilvUIs *uis = lilv_plugin_get_uis(h->p);
  LilvNode *type = uri(h->w, LV2_UI__X11UI);
  fail("No compatible LV2 X11 editor in this bundle");
  EACH(uis, i, uis) {
    const LilvUI *ui = lilv_uis_get(uis, i);
    if (!lilv_ui_is_a(ui, type) || !editor_supported(e, ui))
      continue;
    char *file = lilv_file_uri_parse(str(lilv_ui_get_binary_uri(ui)), NULL);
    if (!file || strncmp(file, path, strlen(path)) ||
        file[strlen(path)] != '/' || !resource(file + strlen(path) + 1))
      continue;
    void *lib = dlopen(file, RTLD_NOW | RTLD_LOCAL);
    lilv_free(file);
    if (!lib) {
      fail("Cannot load LV2 editor binary");
      continue;
    }
    LV2UI_DescriptorFunction descriptor =
        (LV2UI_DescriptorFunction)dlsym(lib, "lv2ui_descriptor");
    if (!descriptor)
      continue;
    for (unsigned j = 0; j < 128; j++) {
      const LV2UI_Descriptor *desc = descriptor(j);
      if (!desc)
        break;
      if (!eq(desc->URI, str(lilv_ui_get_uri(ui))) || !desc->instantiate ||
          !desc->cleanup || !desc->port_event)
        continue;
      char dir[4096];
      snprintf(dir, sizeof dir, "%s/", path);
      LV2UI_Widget widget = NULL;
      e->desc = desc;
      e->updating = true;
      e->handle = desc->instantiate(desc, str(lilv_plugin_get_uri(h->p)), dir,
                                    editor_write, e, &widget, e->features);
      if (!e->handle || !widget) {
        fail("LV2 editor could not open");
        return NULL;
      }
      e->child = (Window)(uintptr_t)widget;
      e->idle = desc->extension_data
                    ? desc->extension_data(LV2_UI__idleInterface)
                    : NULL;
      XWindowAttributes attr;
      if (!XGetWindowAttributes(d, e->child, &attr)) {
        fail("Invalid editor window");
        return NULL;
      }
      editor_resize(e, attr.width, attr.height);
      XMapWindow(d, e->child);
      XMapRaised(d, e->parent);
      XFlush(d);
      lilv_node_free(type);
      lilv_uis_free(uis);
      return e;
    }
  }
  return NULL;
}
void lv_editor_event(Editor *e, unsigned index, float value) {
  e->updating = true;
  e->desc->port_event(e->handle, index, 4, 0, &value);
  e->updating = false;
}
void lv_editor_raise(Editor *e) {
  XMapRaised(e->display, e->parent);
  XFlush(e->display);
}
int lv_editor_idle(Editor *e) {
  e->updating = false;
  Display *d = e->display;
  while (XPending(d)) {
    XEvent ev;
    XNextEvent(d, &ev);
    if ((ev.type == ClientMessage && (Atom)ev.xclient.data.l[0] == e->close) ||
        (ev.type == DestroyNotify && (ev.xdestroywindow.window == e->child ||
                                      ev.xdestroywindow.window == e->parent)))
      return 1;
    if (ev.type == FocusIn && ev.xfocus.detail != NotifyInferior)
      XSetInputFocus(d, e->child, RevertToParent, CurrentTime);
    if (ev.type == ConfigureNotify && ev.xconfigure.window == e->child)
      editor_resize(e, ev.xconfigure.width, ev.xconfigure.height);
  }
  if (e->overflow)
    return fail("Too many native editor messages");
  return e->idle && e->idle->idle(e->handle) ? 1 : 0;
}
void lv_editor_close(Editor *e) {
  e->updating = true;
  e->desc->cleanup(e->handle);
  XDestroyWindow(e->display, e->parent);
  XCloseDisplay(e->display);
  free(e);
}
