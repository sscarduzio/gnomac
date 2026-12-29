// passes.c: 8 pictures drawn in one go, each its own render pass with other corners and indices than the one before; every one must hold just its own rectangles
#define GL_GLEXT_PROTOTYPES
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GL/gl.h>
#include <GL/glext.h>
#include <stdio.h>
enum { S = 256, N = 64, P = 8 };
static GLuint sh(GLuint p, GLenum t, const char *s) { GLuint o = glCreateShader(t); glShaderSource(o, 1, &s, 0); glCompileShader(o); glAttachShader(p, o); return p; }
int main(void) {
    EGLDisplay d = eglGetDisplay(EGL_DEFAULT_DISPLAY); eglInitialize(d, 0, 0); eglBindAPI(EGL_OPENGL_API); EGLint a[] = {EGL_CONTEXT_MAJOR_VERSION, 3, EGL_CONTEXT_MINOR_VERSION, 1, EGL_NONE};
    if (!eglMakeCurrent(d, 0, 0, eglCreateContext(d, EGL_NO_CONFIG_KHR, 0, a))) return puts("no context"), 1;
    printf("%s\n", glGetString(GL_RENDERER)); GLuint p = glCreateProgram(), t[P], f[P], va, b[2]; static unsigned char px[S * S * 4]; static float v[N * 8]; static GLubyte ix[N * 6];
    sh(p, GL_VERTEX_SHADER, "#version 140\nin vec2 q; void main() { gl_Position = vec4(q, 0, 1); }"); sh(p, GL_FRAGMENT_SHADER, "#version 140\nout vec4 o; void main() { o = vec4(1); }"); glLinkProgram(p); glUseProgram(p);
    for (int i = 0; i < N; i++) { float x = i % 8 * .25 - 1, y = i / 8 * .25 - 1, w = .25, c[] = {x, y, x, y + w, x + w, y + w, x + w, y}; int o[] = {0, 1, 2, 0, 2, 3}; for (int k = 0; k < 8; k++) v[i * 8 + k] = c[k]; for (int k = 0; k < 6; k++) ix[i * 6 + k] = i * 4 + o[k]; }
    glGenVertexArrays(1, &va); glBindVertexArray(va); glGenBuffers(2, b); glBindBuffer(GL_ARRAY_BUFFER, b[0]); glBufferData(GL_ARRAY_BUFFER, sizeof v, v, GL_STATIC_DRAW); glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, b[1]); glBufferData(GL_ELEMENT_ARRAY_BUFFER, sizeof ix, ix, GL_STATIC_DRAW);
    glEnableVertexAttribArray(0); glVertexAttribPointer(0, 2, GL_FLOAT, 0, 0, 0); glViewport(0, 0, S, S); glGenTextures(P, t); glGenFramebuffers(P, f); int bad = 0;
    for (int z = 0; z < P; z++) { glBindTexture(GL_TEXTURE_2D, t[z]); glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, S, S, 0, GL_RGBA, GL_UNSIGNED_BYTE, 0); glBindFramebuffer(GL_FRAMEBUFFER, f[z]); glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, t[z], 0); } glFinish();
    // picture z of round r holds the rectangles i with (i * 5 + z + r) % 3 == 0, every other one drawn as a fan
    for (int r = 0; r < 20; r++) {
        for (int z = 0; z < P; z++) { glBindFramebuffer(GL_FRAMEBUFFER, f[z]); glClear(GL_COLOR_BUFFER_BIT); for (int i = 0; i < N; i++) if ((i * 5 + z + r) % 3 == 0) { if (i & 1) glDrawArrays(GL_TRIANGLE_FAN, i * 4, 4); else glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_BYTE, (void *)(size_t)(i * 6)); } }
        for (int z = 0; z < P; z++) { glBindFramebuffer(GL_FRAMEBUFFER, f[z]); glReadPixels(0, 0, S, S, GL_RGBA, GL_UNSIGNED_BYTE, px); int n = 0; for (int k = 0; k < S * S; k++) n += (px[k * 4] > 0) != (((k / S / 32 * 8 + k % S / 32) * 5 + z + r) % 3 == 0); bad += n > 0; } }
    printf("%d pictures, %d wrong\n", 20 * P, bad); return bad > 0; }
