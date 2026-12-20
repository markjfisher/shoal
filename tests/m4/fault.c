// Private fixture. Exit or stop only the disposable probe process.
#include <ladspa.h>
#include <signal.h>
#include <unistd.h>
const LADSPA_Descriptor *ladspa_descriptor(unsigned long i) {
  raise(FAULT);
  return NULL;
}
