// SPDX-License-Identifier: GPL-2.0-or-later
// flat.c: flat-coloured triangles whose index buffers change between draws in every way GL has; prints a checksum per case.
// flat.sh compares the Mac's GPU with Mesa's software renderer.
#define GL_GLEXT_PROTOTYPES
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GL/gl.h>
#include <GL/glext.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
enum { S = 256, V = 300, I = 600 };
static GLuint sh(GLenum t, const char *s) { GLuint o = glCreateShader(t); glShaderSource(o, 1, &s, 0); glCompileShader(o); GLint k; glGetShaderiv(o, GL_COMPILE_STATUS, &k); if (!k) { char l[999]; glGetShaderInfoLog(o, 999, 0, l); puts(l); exit(1); } return o; }
static void fill(void *p, int type, int n) { for (int i = 0; i < n; i++) { int v = rand() % (type == GL_UNSIGNED_BYTE ? 250 : V); if (type == GL_UNSIGNED_BYTE) ((GLubyte *)p)[i] = v; else if (type == GL_UNSIGNED_SHORT) ((GLushort *)p)[i] = v; else ((GLuint *)p)[i] = v; } }
int main(void) {
    EGLDisplay d = eglGetDisplay(EGL_DEFAULT_DISPLAY); eglInitialize(d, 0, 0); eglBindAPI(EGL_OPENGL_API);
    EGLint a[] = {EGL_CONTEXT_MAJOR_VERSION, 3, EGL_CONTEXT_MINOR_VERSION, 3, EGL_NONE};
    EGLContext c = eglCreateContext(d, EGL_NO_CONFIG_KHR, 0, a); if (!eglMakeCurrent(d, 0, 0, c)) { puts("no context"); return 1; }
    fprintf(stderr, "%s\n", glGetString(GL_RENDERER));
    GLuint p = glCreateProgram();
    // whole-pixel corners: both renderers must then cover the same pixels
    glAttachShader(p, sh(GL_VERTEX_SHADER, "#version 330\nflat out vec4 c; uniform int k; void main() { int i = gl_VertexID + k; ivec2 q = ivec2((i * 7919) % 64, (i * 104729 / 7) % 64) * 4; gl_Position = vec4(vec2(q) / 128.0 - 1.0 + 0.001, 0, 1); c = vec4((i * 37) % 256, (i * 91) % 256, i % 256, 255) / 255.0; }"));
    glAttachShader(p, sh(GL_FRAGMENT_SHADER, "#version 330\nflat in vec4 c; out vec4 o; void main() { o = c; }")); glLinkProgram(p); glUseProgram(p); GLint k = glGetUniformLocation(p, "k");
    GLuint t, f, va, b[3]; glGenTextures(1, &t); glBindTexture(GL_TEXTURE_2D, t); glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, S, S, 0, GL_RGBA, GL_UNSIGNED_BYTE, 0);
    glGenFramebuffers(1, &f); glBindFramebuffer(GL_FRAMEBUFFER, f); glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, t, 0); glViewport(0, 0, S, S);
    glGenVertexArrays(1, &va); glBindVertexArray(va); glGenBuffers(3, b);
    static GLubyte px[S * S * 4]; GLenum types[] = {GL_UNSIGNED_BYTE, GL_UNSIGNED_SHORT, GL_UNSIGNED_INT}, prims[] = {GL_TRIANGLES, GL_TRIANGLE_STRIP, GL_TRIANGLE_FAN}; int size[] = {1, 2, 4}; int cases = 0;
    for (int how = 0; how < 5; how++) for (int ty = 0; ty < 3; ty++) for (int pr = 0; pr < 3; pr++) for (int first = 0; first < 2; first++) {
        srand(how * 1000 + ty * 100 + pr * 10 + first); GLuint tmp[I]; int bytes = I * size[ty]; glProvokingVertex(first ? GL_FIRST_VERTEX_CONVENTION : GL_LAST_VERTEX_CONVENTION);
        fill(tmp, types[ty], I); glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, b[0]); glBufferData(GL_ELEMENT_ARRAY_BUFFER, bytes, tmp, GL_STATIC_DRAW); glBindBuffer(GL_COPY_READ_BUFFER, b[1]); glBufferData(GL_COPY_READ_BUFFER, bytes, tmp, GL_STATIC_DRAW);
        glClearColor(0, 0, 0, 1); glClear(GL_COLOR_BUFFER_BIT);
        for (int n = 0; n < 12; n++) {
            glUniform1i(k, n); glDrawElements(prims[pr], 6 + n * 3, types[ty], (void *)(size_t)(n * 12 * size[ty]));
            if (how == 1) { fill(tmp, types[ty], I); glBufferSubData(GL_ELEMENT_ARRAY_BUFFER, 0, bytes, tmp); } // written over
            if (how == 2) { fill(tmp, types[ty], I); glBufferData(GL_ELEMENT_ARRAY_BUFFER, bytes, tmp, GL_DYNAMIC_DRAW); } // replaced
            if (how == 3) { fill(tmp, types[ty], I); glBufferSubData(GL_COPY_READ_BUFFER, 0, bytes, tmp); glCopyBufferSubData(GL_COPY_READ_BUFFER, GL_ELEMENT_ARRAY_BUFFER, 0, 0, bytes); } // copied by the GPU
            if (how == 4) { glReadBuffer(GL_COLOR_ATTACHMENT0); glBindBuffer(GL_PIXEL_PACK_BUFFER, b[0]); // from the picture itself: draws, then indices made of its pixels
                if (types[ty] == GL_UNSIGNED_BYTE) glReadPixels(n * 8, 40, bytes / 4 > S ? S : bytes / 4, 1, GL_RGBA, GL_UNSIGNED_BYTE, 0); glBindBuffer(GL_PIXEL_PACK_BUFFER, 0); }
        }
        glReadPixels(0, 0, S, S, GL_RGBA, GL_UNSIGNED_BYTE, px); unsigned h = 5381, lit = 0; for (int i = 0; i < S * S * 4; i++) { h = h * 33 + px[i]; if (i % 4 != 3) lit += px[i] != 0; }
        printf("how %d type %d prim %d first %d: %08x lit %u\n", how, ty, pr, first, h, lit); cases++;
    }
    printf("error %x, %d cases\n", glGetError(), cases); return 0;
}
