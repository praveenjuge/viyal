// Viyal is a Mac app. Elsewhere the window still opens, for tests and screenshots, without the
// native extras.
#include "bridge.h"

void viyal_attach(uint64_t host) { (void)host; }
int32_t viyal_is_dark(void) { return 1; }
int32_t viyal_popup(const char *items) { (void)items; return -1; }
int32_t viyal_drag(const char *files, const char *text) { (void)files; (void)text; return 0; }
void viyal_move_window(void) {}
void viyal_zoom_window(void) {}
