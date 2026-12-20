#include <X11/Xlib.h>
#include <assert.h>
#include <stdio.h>
int main() {
  Display *d = XOpenDisplay(NULL);
  assert(d);
  for (int i = 0; i < 2; i++) {
    Window w =
        XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 640, 360, 0, 0, 0);
    XMapWindow(d, w);
    XSetInputFocus(d, w, RevertToParent, CurrentTime);
    Window focus;
    int revert;
    XGetInputFocus(d, &focus, &revert);
    assert(w == focus);
    XResizeWindow(d, w, 800, 450);
    XWindowAttributes a;
    assert(XGetWindowAttributes(d, w, &a) && a.width == 800 && a.height == 450);
    XDestroyWindow(d, w);
    XSync(d, False);
    puts("Host parent open, focus, resize 640x360 to 800x450, close");
  }
  XCloseDisplay(d);
}
