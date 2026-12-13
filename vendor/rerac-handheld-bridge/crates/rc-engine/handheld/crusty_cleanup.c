/* ISC, same license as ReRAC. Only loaded with the hash-pinned Crusty 0.4.
 * Its public terminate/release entry points return false unconditionally;
 * destroy/make-current are frontend no-ops. Make-current must reach the driver
 * so wgpu's context lock can move the actual context between worker threads.
 * At final display termination,
 * release the actual single SDL backend's EGL resources through Crusty's
 * existing native-driver dispatch. Never substitute a successful return value.
 */
#define _GNU_SOURCE
#include <EGL/egl.h>
#include <dlfcn.h>
#include <stdbool.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>

extern bool call_from_backend(void *caller);
extern EGLDisplay get_backend_display(void);
extern EGLContext get_backend_context(void);
extern EGLSurface get_backend_surface(void);
extern EGLBoolean _eglMakeCurrent(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
extern EGLBoolean _eglDestroySurface(EGLDisplay, EGLSurface);
extern EGLBoolean _eglDestroyContext(EGLDisplay, EGLContext);
extern EGLBoolean _eglTerminate(EGLDisplay);
extern EGLBoolean _eglReleaseThread(void);
extern int _SDL_GL_MakeCurrent(void *, void *);

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static EGLDisplay finished = EGL_NO_DISPLAY;
static pthread_once_t sdl_once = PTHREAD_ONCE_INIT;
static void *(*sdl_current_window)(void);
static void *(*sdl_current_context)(void);
static void *backend_window;

static void sdl_functions(void) {
    const char *path = getenv("CRUSTY_LIBSDL");
    void *library = path ? dlopen(path, RTLD_NOW | RTLD_NOLOAD) : NULL;
    if (library) {
        sdl_current_window = dlsym(library, "SDL_GL_GetCurrentWindow");
        sdl_current_context = dlsym(library, "SDL_GL_GetCurrentContext");
        dlclose(library);
    }
}

EGLBoolean eglMakeCurrent(EGLDisplay display, EGLSurface draw, EGLSurface read,
                          EGLContext context) {
    /* Native SDL calls must reach EGL directly, including recursive calls from
     * SDL_GL_MakeCurrent below. The frontend's single physical context also
     * needs SDL's per-thread current-window state: its swap entry point silently
     * skips the physical MALI backend without that state. That backend rotates
     * native surfaces and signals its display thread; a bare EGL swap is not a
     * substitute. Capture the window on the initialization thread, then let
     * native SDL bind its current back buffer on each render worker. */
    if (!call_from_backend(__builtin_return_address(0)) &&
        display == get_backend_display()) {
        pthread_once(&sdl_once, sdl_functions);
        pthread_mutex_lock(&lock);
        if (!backend_window && sdl_current_window && sdl_current_context &&
            sdl_current_context() == get_backend_context())
            backend_window = sdl_current_window();
        void *window = backend_window;
        pthread_mutex_unlock(&lock);
        if (window && draw == read &&
            ((context == EGL_NO_CONTEXT && draw == EGL_NO_SURFACE) ||
             (context == get_backend_context() &&
              (draw == EGL_NO_SURFACE || draw == get_backend_surface())))) {
            int result = _SDL_GL_MakeCurrent(context == EGL_NO_CONTEXT ? NULL : window,
                                            context);
            return result == 0 ? EGL_TRUE : EGL_FALSE;
        }
    }
    return _eglMakeCurrent(display, draw, read, context);
}

EGLBoolean eglTerminate(EGLDisplay display) {
    /* SDL's own driver calls must retain their native behavior, including
     * failures during backend initialization. Do not initialize a backend. */
    if (call_from_backend(__builtin_return_address(0)) || display == EGL_NO_DISPLAY)
        return _eglTerminate(display);
    pthread_mutex_lock(&lock);
    EGLBoolean ok = EGL_TRUE;
    if (display != finished && display == get_backend_display()) {
        EGLSurface surface = get_backend_surface();
        EGLContext context = get_backend_context();
#define CLEAN(call) do { ok = (call); fprintf(stderr, "ReRAC EGL cleanup: %s returned %u\n", #call, ok); if (ok != EGL_TRUE) goto done; } while (0)
        CLEAN(_eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT));
        if (surface != EGL_NO_SURFACE) CLEAN(_eglDestroySurface(display, surface));
        if (context != EGL_NO_CONTEXT) CLEAN(_eglDestroyContext(display, context));
        CLEAN(_eglTerminate(display));
        finished = display;
        CLEAN(_eglReleaseThread());
#undef CLEAN
    } else {
        ok = _eglTerminate(display);
    }
done:
    pthread_mutex_unlock(&lock);
    return ok;
}

EGLBoolean eglReleaseThread(void) {
    return _eglReleaseThread();
}
