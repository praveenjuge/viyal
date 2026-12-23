// What Blood's UI host doesn't offer yet: the app's own menu items, context menus, file drags in
// and out, and following the system's light or dark look. Mac events are queued here and wake
// the main loop through a pipe; workers use the same pipe when they have an answer.
#pragma once
#include <stdint.h>

enum {
    VIYAL_NONE = 0,
    VIYAL_MENU = 1,       // a menu item's name
    VIYAL_DROP = 2,       // paths, one a line
    VIYAL_DRAG_OVER = 3,
    VIYAL_DRAG_LEAVE = 4,
    VIYAL_DRAG_ENDED = 5, // "1" when something took it
    VIYAL_LOOK = 6,       // "1" when dark
};

// The pipe's end to watch, or -1.
int32_t viyal_wake_fd(void);
void viyal_wake(void);
// Empties the pipe. Call before reading what's new.
void viyal_wake_clear(void);

// Queues an event for the main loop. `text` is copied.
void viyal_push(int32_t kind, const char *text);
// Takes the oldest event into `out`; its kind, or VIYAL_NONE. `len` is the text's full length,
// and an event that doesn't fit in `cap` stays queued.
int32_t viyal_next(uint8_t *out, int64_t cap, int64_t *len);

// Hooks up the window that `host` stands for.
void viyal_attach(uint64_t host);
int32_t viyal_is_dark(void);
// Shows a menu at the mouse. `items` holds "label\n" for each, a blank line for a separator.
// The picked line, or -1.
int32_t viyal_popup(const char *items);
// Drags files out; `files` are paths, one a line, and `text` goes along when it isn't empty.
int32_t viyal_drag(const char *files, const char *text);
void viyal_move_window(void);
void viyal_zoom_window(void);
