/* ISC, same license as ReRAC. Only load with the pinned Crusty framebuffer
 * backend after the presentation controller has set up the physical slots.
 * A successful pan transfers ownership. The next window binding waits until
 * its slot is free, leaving offscreen scene rendering free to run meanwhile.
 */
#define _GNU_SOURCE
#include <EGL/egl.h>
#include <dlfcn.h>
#include <errno.h>
#include <linux/fb.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#ifndef RERAC_FB_SLOTS
#define RERAC_FB_SLOTS 4
#endif
#ifndef RERAC_FB_WAIT_ON_BIND
#define RERAC_FB_WAIT_ON_BIND 1
#endif
#if RERAC_FB_SLOTS != 3 && RERAC_FB_SLOTS != 4
#error "Only measured three/four-slot modes are supported"
#endif
#define QUEUE_DEPTH (RERAC_FB_SLOTS-2)
#define FIFO_CAPACITY (RERAC_FB_SLOTS-1)
#define VIRTUAL_HEIGHT (480*RERAC_FB_SLOTS)

extern bool call_from_backend(void *);
extern EGLBoolean _eglSwapBuffers(EGLDisplay, EGLSurface);
extern EGLBoolean _eglTerminate(EGLDisplay);
static int (*real_ioctl)(int, unsigned long, ...);
static EGLBoolean (*outer_swap)(EGLDisplay,EGLSurface);
static EGLBoolean (*outer_terminate)(EGLDisplay);
#if RERAC_FB_WAIT_ON_BIND
static PFNEGLMAKECURRENTPROC outer_make_current;
extern EGLBoolean _eglMakeCurrent(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
static uint64_t permitted_swap;
#endif
static pthread_once_t resolve_once = PTHREAD_ONCE_INIT;
static pthread_mutex_t mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static pthread_t worker;
static bool active, stopping, worker_started;
static int owned_fd = -1;
static dev_t framebuffer_device;
static struct fb_var_screeninfo shown, queue[FIFO_CAPACITY];
static unsigned head, queued_count;
static bool in_flight;
static uint64_t swaps, enqueued, completed, cache_hits, pan_ns, gate_ns;
static EGLDisplay counted_display=EGL_NO_DISPLAY;
static EGLSurface counted_surface=EGL_NO_SURFACE;

static void fatal(const char *why) {
    fprintf(stderr,"ReRAC async-pan fatal: %s\n",why);
    fflush(stderr);
    _exit(86);
}
static uint64_t now_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC,&t);
    return (uint64_t)t.tv_sec*1000000000ull+t.tv_nsec;
}
static void resolve(void) {
    *(void **)(&real_ioctl)=dlsym(RTLD_NEXT,"ioctl");
    *(void **)(&outer_swap)=dlsym(RTLD_NEXT,"eglSwapBuffers");
    *(void **)(&outer_terminate)=dlsym(RTLD_NEXT,"eglTerminate");
    if (!real_ioctl || !outer_swap || !outer_terminate) fatal("missing native dispatch");
#if RERAC_FB_WAIT_ON_BIND
    *(void **)(&outer_make_current)=dlsym(RTLD_NEXT,"eglMakeCurrent");
    if (!outer_make_current) fatal("missing native context binding");
#endif
}
/* Called with mutex held. Absolute deadline bounds a broken ownership chain. */
static void wait_until(uint64_t target) {
    struct timespec deadline;
    clock_gettime(CLOCK_REALTIME,&deadline);
    deadline.tv_sec += 3;
    while (completed < target) {
        int r=pthread_cond_timedwait(&changed,&mutex,&deadline);
        if (r) fatal("flip completion timeout; no ownership released");
    }
}
static bool same_mode(const struct fb_var_screeninfo *v) {
    return v->xres==640 && v->yres==480 && v->xres_virtual==640 &&
        v->yres_virtual==VIRTUAL_HEIGHT && v->bits_per_pixel==32 && v->xoffset==0 &&
        v->yoffset<VIRTUAL_HEIGHT && v->yoffset%480==0;
}
static void *display_worker(void *unused) {
    (void)unused;
    pthread_mutex_lock(&mutex);
    for (;;) {
        while (!queued_count && !stopping) pthread_cond_wait(&changed,&mutex);
        if (!queued_count && stopping) break;
        struct fb_var_screeninfo next=queue[head];
        head=(head+1)%FIFO_CAPACITY;
        --queued_count;
        in_flight=true;
        if (next.yoffset != (shown.yoffset+480)%VIRTUAL_HEIGHT) fatal("non-sequential physical buffer");
        pthread_mutex_unlock(&mutex);
        uint32_t requested_y=next.yoffset;
        uint64_t begin=now_ns();
        int r=real_ioctl(owned_fd,FBIOPAN_DISPLAY,&next);
        uint64_t elapsed=now_ns()-begin;
        pthread_mutex_lock(&mutex);
        if (r || !same_mode(&next) || next.yoffset!=requested_y) fatal("native pan failed or changed mode");
        shown.xoffset=next.xoffset;
        shown.yoffset=next.yoffset;
        pan_ns+=elapsed;
        ++completed;
        in_flight=false;
        pthread_cond_broadcast(&changed);
    }
    pthread_mutex_unlock(&mutex);
    return NULL;
}
static void start(int fd) {
    struct stat st;
    struct fb_fix_screeninfo fixed;
    if (fstat(fd,&st) || !S_ISCHR(st.st_mode)) fatal("not framebuffer character device");
    if (real_ioctl(fd,FBIOGET_VSCREENINFO,&shown) || real_ioctl(fd,FBIOGET_FSCREENINFO,&fixed)) fatal("cannot query framebuffer");
    if (!same_mode(&shown) || fixed.line_length!=2560 || fixed.smem_len<2560u*VIRTUAL_HEIGHT) fatal("required physical buffers unavailable");
    owned_fd=dup(fd);
    if (owned_fd<0) fatal("cannot retain framebuffer descriptor");
    framebuffer_device=st.st_rdev;
    active=true;
    if (pthread_create(&worker,NULL,display_worker,NULL)) fatal("cannot start pan worker");
    worker_started=true;
    fprintf(stderr,"ReRAC async-pan: buffers=%u queue=%u capacity=%u stride=%u initial_y=%u\n",RERAC_FB_SLOTS,QUEUE_DEPTH,fixed.smem_len,fixed.line_length,shown.yoffset);
}
int ioctl(int fd,unsigned long request,...) {
    va_list ap;
    va_start(ap,request);
    void *arg=va_arg(ap,void *);
    va_end(ap);
    int saved_errno=errno;
    pthread_once(&resolve_once,resolve);
    if (request!=FBIOPAN_DISPLAY && request!=FBIOGET_VSCREENINFO && request!=FBIOPUT_VSCREENINFO) {
        errno=saved_errno;
        return real_ioctl(fd,request,arg);
    }
    pthread_mutex_lock(&mutex);
    struct stat st;
    bool ours=active && !fstat(fd,&st) && st.st_rdev==framebuffer_device;
    if (ours && request==FBIOGET_VSCREENINFO && !stopping) {
        if (!arg) fatal("null framebuffer query");
        *(struct fb_var_screeninfo *)arg=shown;
        ++cache_hits;
        pthread_mutex_unlock(&mutex);
        errno=saved_errno;
        return 0;
    }
    if (ours && request==FBIOPUT_VSCREENINFO && !stopping) fatal("mode mutation while rendering");
    if (request==FBIOPAN_DISPLAY && !stopping) {
        if (!arg || !same_mode(arg)) fatal("unexpected pan mode");
        if (!active) start(fd);
        else if (!ours) fatal("second framebuffer");
        if (queued_count==FIFO_CAPACITY || enqueued>=swaps) fatal("unexpected swap/pan correspondence");
        queue[(head+queued_count)%FIFO_CAPACITY]=*(struct fb_var_screeninfo *)arg;
        ++queued_count;
        ++enqueued;
        pthread_cond_broadcast(&changed);
        pthread_mutex_unlock(&mutex);
        errno=saved_errno;
        return 0;
    }
    pthread_mutex_unlock(&mutex);
    errno=saved_errno;
    return real_ioctl(fd,request,arg);
}
#if RERAC_FB_WAIT_ON_BIND
EGLBoolean eglMakeCurrent(EGLDisplay display, EGLSurface draw, EGLSurface read, EGLContext context) {
    if (call_from_backend(__builtin_return_address(0)))
        return _eglMakeCurrent(display, draw, read, context);
    pthread_once(&resolve_once, resolve);
    pthread_mutex_lock(&mutex);
    if (swaps && !stopping && draw == counted_surface && display == counted_display
        && permitted_swap != swaps) {
        uint64_t begin = now_ns();
        wait_until(swaps > QUEUE_DEPTH ? swaps - QUEUE_DEPTH : 0);
        gate_ns += now_ns() - begin;
        permitted_swap = swaps;
    }
    pthread_mutex_unlock(&mutex);
    return outer_make_current(display, draw, read, context);
}
#endif

EGLBoolean eglSwapBuffers(EGLDisplay display,EGLSurface surface) {
    if (call_from_backend(__builtin_return_address(0))) return _eglSwapBuffers(display,surface);
    pthread_once(&resolve_once,resolve);
    pthread_mutex_lock(&mutex);
    if (stopping) fatal("swap after display teardown");
    if (!swaps) { counted_display=display; counted_surface=surface; }
    if (display!=counted_display || surface!=counted_surface || display==EGL_NO_DISPLAY || surface==EGL_NO_SURFACE)
        fatal("unexpected display/surface identity");
#if RERAC_FB_WAIT_ON_BIND
    if (permitted_swap != swaps) fatal("window buffer was not released before the next swap");
    ++swaps;
#else
    uint64_t serial=++swaps;
#endif
    pthread_mutex_unlock(&mutex);
    EGLBoolean result=outer_swap(display,surface);
    if (result!=EGL_TRUE) fatal("physical swap failed");
#if !RERAC_FB_WAIT_ON_BIND
    uint64_t begin=now_ns();
    pthread_mutex_lock(&mutex);
    wait_until(serial>QUEUE_DEPTH ? serial-QUEUE_DEPTH : 0);
    gate_ns+=now_ns()-begin;
    pthread_mutex_unlock(&mutex);
#endif
    return result;
}
static void drain(void) {
    pthread_mutex_lock(&mutex);
    if (stopping) { pthread_mutex_unlock(&mutex); return; }
    wait_until(swaps);
    if (queued_count || in_flight || enqueued!=completed) fatal("incomplete display drain");
    stopping=true;
    pthread_cond_broadcast(&changed);
    bool join=worker_started;
    pthread_mutex_unlock(&mutex);
    if (join) pthread_join(worker,NULL);
    if (owned_fd>=0) { close(owned_fd); owned_fd=-1; }
}
EGLBoolean eglTerminate(EGLDisplay display) {
    if (call_from_backend(__builtin_return_address(0))) return _eglTerminate(display);
    pthread_once(&resolve_once,resolve);
    pthread_mutex_lock(&mutex);
    bool target=swaps && display==counted_display;
    pthread_mutex_unlock(&mutex);
    if (target) drain();
    return outer_terminate(display);
}
__attribute__((destructor)) static void finish(void) {
    drain();
#if RERAC_FB_WAIT_ON_BIND
    fprintf(stderr, "ReRAC window reuse gates: %llu\n", (unsigned long long)permitted_swap);
#endif
    fprintf(stderr,"ReRAC async-pan summary: swaps=%llu enqueued=%llu completed=%llu cached_gets=%llu pan_mean_ms=%.3f gate_total_ms=%.3f\n",
        (unsigned long long)swaps,(unsigned long long)enqueued,(unsigned long long)completed,
        (unsigned long long)cache_hits,completed?(double)pan_ns/completed/1e6:0,gate_ns/1e6);
}
