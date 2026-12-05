// GLES 3.1 pbuffer probe adapted from ReRAC tools/handheld/probes/gles.c.
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl31.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void json_string(const char *text) {
    putchar('"');
    if (text) for (const unsigned char *p = (const unsigned char *)text; *p; ++p) {
        if (*p == '"' || *p == '\\') putchar('\\');
        if (*p < 32) printf("\\u%04x", *p); else putchar(*p);
    }
    putchar('"');
}

static GLuint shader(GLenum stage, const char *source) {
    GLuint object = glCreateShader(stage);
    glShaderSource(object, 1, &source, NULL);
    glCompileShader(object);
    GLint compiled;
    glGetShaderiv(object, GL_COMPILE_STATUS, &compiled);
    if (!compiled) {
        char log[4096];
        glGetShaderInfoLog(object, sizeof(log), NULL, log);
        fprintf(stderr, "shader compilation failed: %s\n", log);
        return 0;
    }
    return object;
}

int main(int argc, char **argv) {
    const int storage = argc == 2 && strcmp(argv[1], "--storage") == 0;
    if (argc > 2 || (argc == 2 && !storage)) {
        fprintf(stderr, "usage: %s [--storage]\n", argv[0]);
        return 2;
    }
    const int data_textures = !storage;
    EGLDisplay display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    EGLint egl_major, egl_minor;
    if (display == EGL_NO_DISPLAY || !eglInitialize(display, &egl_major, &egl_minor)) {
        fprintf(stderr, "eglInitialize failed: 0x%x\n", eglGetError());
        return 2;
    }
    if (!eglBindAPI(EGL_OPENGL_ES_API)) return 3;
    const EGLint config_attributes[] = {
        EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_NONE
    };
    EGLConfig config;
    EGLint count;
    if (!eglChooseConfig(display, config_attributes, &config, 1, &count) || count != 1) {
        fprintf(stderr, "no GLES pbuffer config: 0x%x\n", eglGetError());
        return 4;
    }
    const EGLint context_attributes[] = {EGL_CONTEXT_MAJOR_VERSION_KHR, 3, EGL_CONTEXT_MINOR_VERSION_KHR, 1, EGL_NONE};
    EGLContext context = eglCreateContext(display, config, EGL_NO_CONTEXT, context_attributes);
    const EGLint surface_attributes[] = {EGL_WIDTH, 16, EGL_HEIGHT, 16, EGL_NONE};
    EGLSurface surface = eglCreatePbufferSurface(display, config, surface_attributes);
    if (context == EGL_NO_CONTEXT || surface == EGL_NO_SURFACE || !eglMakeCurrent(display, surface, surface, context)) {
        fprintf(stderr, "GLES 3.1 pbuffer context failed: 0x%x\n", eglGetError());
        return 5;
    }
    GLint major, minor, vertex_blocks, fragment_blocks, compute_blocks, bindings, texture_size, array_layers, attributes, samples, extensions, vertex_images, vertex_textures;
    GLint64 block_size;
    glGetIntegerv(GL_MAJOR_VERSION, &major);
    glGetIntegerv(GL_MINOR_VERSION, &minor);
    glGetIntegerv(GL_MAX_VERTEX_SHADER_STORAGE_BLOCKS, &vertex_blocks);
    glGetIntegerv(GL_MAX_VERTEX_IMAGE_UNIFORMS, &vertex_images);
    glGetIntegerv(GL_MAX_VERTEX_TEXTURE_IMAGE_UNITS, &vertex_textures);
    glGetIntegerv(GL_MAX_FRAGMENT_SHADER_STORAGE_BLOCKS, &fragment_blocks);
    glGetIntegerv(GL_MAX_COMPUTE_SHADER_STORAGE_BLOCKS, &compute_blocks);
    glGetIntegerv(GL_MAX_SHADER_STORAGE_BUFFER_BINDINGS, &bindings);
    glGetInteger64v(GL_MAX_SHADER_STORAGE_BLOCK_SIZE, &block_size);
    glGetIntegerv(GL_MAX_TEXTURE_SIZE, &texture_size);
    glGetIntegerv(GL_MAX_ARRAY_TEXTURE_LAYERS, &array_layers);
    glGetIntegerv(GL_MAX_VERTEX_ATTRIBS, &attributes);
    glGetIntegerv(GL_MAX_SAMPLES, &samples);
    glGetIntegerv(GL_NUM_EXTENSIONS, &extensions);
    printf("{\"schema\":1,\"kind\":\"native-gles-pbuffer-probe\",\"presented\":false,\"egl_version\":\"%d.%d\",\"egl_vendor\":", egl_major, egl_minor);
    json_string(eglQueryString(display, EGL_VENDOR));
    printf(",\"gl_vendor\":"); json_string((const char *)glGetString(GL_VENDOR));
    printf(",\"renderer\":"); json_string((const char *)glGetString(GL_RENDERER));
    printf(",\"version\":"); json_string((const char *)glGetString(GL_VERSION));
    printf(",\"glsl\":"); json_string((const char *)glGetString(GL_SHADING_LANGUAGE_VERSION));
    printf(",\"limits\":{\"major\":%d,\"minor\":%d,\"vertex_ssbo\":%d,\"fragment_ssbo\":%d,\"compute_ssbo\":%d,\"ssbo_bindings\":%d,\"ssbo_bytes\":%lld,\"texture_size\":%d,\"array_layers\":%d,\"vertex_attributes\":%d,\"samples\":%d},\"extensions\":[", major, minor, vertex_blocks, fragment_blocks, compute_blocks, bindings, (long long)block_size, texture_size, array_layers, attributes, samples);
    for (GLint i = 0; i < extensions; ++i) {
        if (i) putchar(',');
        json_string((const char *)glGetStringi(GL_EXTENSIONS, (GLuint)i));
    }
    printf("]");
    printf(",\"vertex_images\":%d,\"vertex_textures\":%d,\"vertex_data_textures\":%s",
           vertex_images, vertex_textures, data_textures ? "true" : "false");
    const int resources_sufficient = data_textures ? vertex_textures >= 8 : vertex_blocks >= 8 && bindings >= 8;
    if (glGetError() != GL_NO_ERROR || major < 3 || (major == 3 && minor < 1) || !resources_sufficient) {
        printf(",\"passed\":false,\"error\":\"Insufficient actual GLES limits\"}\n");
        return 6;
    }
    const char *vertex_storage =
        "#version 310 es\n"
        "layout(std430,binding=0) readonly buffer A { uint a[]; };\n"
        "layout(std430,binding=1) readonly buffer B { uint b[]; };\n"
        "layout(std430,binding=2) readonly buffer C { uint c[]; };\n"
        "layout(std430,binding=3) readonly buffer D { uint d[]; };\n"
        "layout(std430,binding=4) readonly buffer E { uint e[]; };\n"
        "layout(std430,binding=5) readonly buffer F { uint f[]; };\n"
        "layout(std430,binding=6) readonly buffer G { uint g[]; };\n"
        "layout(std430,binding=7) readonly buffer H { uint h[]; };\n"
        "flat out highp uint total;\n"
        "void main() { const vec2 p[3]=vec2[3](vec2(-1,-1),vec2(3,-1),vec2(-1,3));"
        "total=a[0]+b[0]+c[0]+d[0]+e[0]+f[0]+g[0]+h[0]; gl_Position=vec4(p[gl_VertexID],0,1); }\n";
    const char *vertex_texture =
        "#version 310 es\n"
        "layout(binding=0) uniform highp usampler2D a;\n"
        "layout(binding=1) uniform highp usampler2D b;\n"
        "layout(binding=2) uniform highp usampler2D c;\n"
        "layout(binding=3) uniform highp usampler2D d;\n"
        "layout(binding=4) uniform highp usampler2D e;\n"
        "layout(binding=5) uniform highp usampler2D f;\n"
        "layout(binding=6) uniform highp usampler2D g;\n"
        "layout(binding=7) uniform highp usampler2D h;\n"
        "flat out highp uint total;\n"
        "void main() { const vec2 p[3]=vec2[3](vec2(-1,-1),vec2(3,-1),vec2(-1,3));"
        "uvec4 av=texelFetch(a,ivec2(0),0);"
        "total=av.r+texelFetch(b,ivec2(0),0).r+texelFetch(c,ivec2(0),0).r+texelFetch(d,ivec2(0),0).r"
        "+texelFetch(e,ivec2(0),0).r+texelFetch(f,ivec2(0),0).r+texelFetch(g,ivec2(0),0).r+texelFetch(h,ivec2(0),0).r;"
        "if (av.b!=0xff123456u || floatBitsToUint(uintBitsToFloat(av.g))!=0x3f800000u) total=0u;"
        "gl_Position=vec4(p[gl_VertexID],0,1); }\n";
    const char *fragment =
        "#version 310 es\nprecision highp float;\nprecision highp int;\nflat in highp uint total;\n"
        "layout(location=0) out uvec4 color;\nvoid main() { color=uvec4(total,64u,128u,255u); }\n";
    GLuint vs = shader(GL_VERTEX_SHADER, data_textures ? vertex_texture : vertex_storage), fs = shader(GL_FRAGMENT_SHADER, fragment);
    if (!vs || !fs) {
        printf(",\"passed\":false,\"error\":\"shader compilation failed\"}\n");
        return 7;
    }
    GLuint program = glCreateProgram();
    glAttachShader(program, vs); glAttachShader(program, fs); glLinkProgram(program);
    GLint linked;
    glGetProgramiv(program, GL_LINK_STATUS, &linked);
    if (!linked) {
        char log[4096]; glGetProgramInfoLog(program, sizeof(log), NULL, log);
        fprintf(stderr, "shader link failed: %s\n", log);
        printf(",\"passed\":false,\"error\":\"shader link failed\"}\n");
        return 8;
    }
    // An integer attachment tests the raw data exactly, without normalized
    // framebuffer quantization or dithering obscuring a one-bit data error.
    GLuint framebuffer, attachment;
    glGenFramebuffers(1, &framebuffer);
    glBindFramebuffer(GL_FRAMEBUFFER, framebuffer);
    glGenTextures(1, &attachment);
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_2D, attachment);
    glTexStorage2D(GL_TEXTURE_2D, 1, GL_RGBA8UI, 16, 16);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, attachment, 0);
    if (glCheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE) {
        printf(",\"passed\":false,\"error\":\"integer framebuffer incomplete\"}\n");
        return 10;
    }
    printf(",\"readback_format\":\"rgba8ui\"");
    GLuint buffers[8] = {0}, textures[8] = {0}, vao;
    if (data_textures) {
        glGenTextures(8, textures);
        for (GLuint i = 0; i < 8; ++i) {
            const GLuint values[4] = {i + 1, 0x3f800000u, 0xff123456u, 0};
            glActiveTexture(GL_TEXTURE0 + i);
            glBindTexture(GL_TEXTURE_2D, textures[i]);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA32UI, 1, 1, 0, GL_RGBA_INTEGER, GL_UNSIGNED_INT, values);
        }
    } else {
        glGenBuffers(8, buffers);
        for (GLuint i = 0; i < 8; ++i) {
            GLuint value = i + 1;
            glBindBuffer(GL_SHADER_STORAGE_BUFFER, buffers[i]);
            glBufferData(GL_SHADER_STORAGE_BUFFER, sizeof(value), &value, GL_STATIC_DRAW);
            glBindBufferBase(GL_SHADER_STORAGE_BUFFER, i, buffers[i]);
        }
    }
    glGenVertexArrays(1, &vao); glBindVertexArray(vao);
    const GLuint clear[4] = {0, 0, 0, 255};
    glViewport(0, 0, 16, 16); glClearBufferuiv(GL_COLOR, 0, clear);
    glUseProgram(program); glDrawArrays(GL_TRIANGLES, 0, 3);
    unsigned char pixel[4] = {0}; glReadPixels(8, 8, 1, 1, GL_RGBA_INTEGER, GL_UNSIGNED_BYTE, pixel);
    GLenum error = glGetError();
    printf(",\"pixel\":[%u,%u,%u,%u],\"gl_error\":%u", pixel[0], pixel[1], pixel[2], pixel[3], error);
    int passed = error == GL_NO_ERROR && pixel[0] == 36 && pixel[1] == 64 && pixel[2] == 128 && pixel[3] == 255;
    glDeleteVertexArrays(1, &vao); glDeleteBuffers(8, buffers);
    glDeleteTextures(8, textures);
    glBindFramebuffer(GL_FRAMEBUFFER, 0);
    glDeleteFramebuffers(1, &framebuffer); glDeleteTextures(1, &attachment);
    glDeleteProgram(program); glDeleteShader(vs); glDeleteShader(fs);
    if (glGetError() != GL_NO_ERROR) passed = 0;
    if (!eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT) ||
        !eglDestroySurface(display, surface) || !eglDestroyContext(display, context) || !eglTerminate(display)) passed = 0;
    printf(",\"passed\":%s}\n", passed ? "true" : "false");
    return passed ? 0 : 9;
}
