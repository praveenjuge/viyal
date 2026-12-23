#include "bridge.h"

#include <fcntl.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int g_pipe[2] = {-1, -1};
static pthread_once_t g_once = PTHREAD_ONCE_INIT;

static void open_pipe(void) {
    if (pipe(g_pipe) != 0) {
        g_pipe[0] = g_pipe[1] = -1;
        return;
    }
    for (int i = 0; i < 2; i++) {
        (void)fcntl(g_pipe[i], F_SETFL, O_NONBLOCK);
        (void)fcntl(g_pipe[i], F_SETFD, FD_CLOEXEC);
    }
}

int32_t viyal_wake_fd(void) {
    (void)pthread_once(&g_once, open_pipe);
    return g_pipe[0];
}

void viyal_wake(void) {
    (void)viyal_wake_fd();
    // A full pipe is awake already.
    if (g_pipe[1] >= 0) {
        ssize_t n = write(g_pipe[1], "!", 1);
        (void)n;
    }
}

void viyal_wake_clear(void) {
    char buf[64];
    if (g_pipe[0] < 0) return;
    while (read(g_pipe[0], buf, sizeof buf) > 0) {}
}

typedef struct Event {
    struct Event *next;
    int32_t kind;
    size_t len;
    char text[];
} Event;

static pthread_mutex_t g_mu = PTHREAD_MUTEX_INITIALIZER;
static Event *g_head = NULL;
static Event *g_tail = NULL;

void viyal_push(int32_t kind, const char *text) {
    size_t len = text ? strlen(text) : 0;
    Event *e = malloc(sizeof(Event) + len + 1);
    if (!e) return;
    e->next = NULL;
    e->kind = kind;
    e->len = len;
    memcpy(e->text, text ? text : "", len + 1);
    pthread_mutex_lock(&g_mu);
    if (g_tail) g_tail->next = e; else g_head = e;
    g_tail = e;
    pthread_mutex_unlock(&g_mu);
    viyal_wake();
}

int32_t viyal_next(uint8_t *out, int64_t cap, int64_t *len) {
    pthread_mutex_lock(&g_mu);
    Event *e = g_head;
    *len = e ? (int64_t)e->len : 0;
    if (e && *len <= cap) {
        g_head = e->next;
        if (!g_head) g_tail = NULL;
    } else if (e) {
        pthread_mutex_unlock(&g_mu);
        return e->kind;
    }
    pthread_mutex_unlock(&g_mu);
    if (!e) return VIYAL_NONE;
    int32_t kind = e->kind;
    memcpy(out, e->text, e->len);
    free(e);
    return kind;
}
