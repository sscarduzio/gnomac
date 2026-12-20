/* Repro 5: glDrawElements with GL_UNSIGNED_BYTE indices (what Cogl uses for text glyph quads and St 9-slice backgrounds).
   Draws a full-viewport quad (2 triangles) into a 32x32 RGBA8 FBO with ubyte, ushort and uint indices, from an
   element buffer and (GLES only) from client memory, and with glDrawArrays as control. Reads back the centre pixel.
   Build: cc -O1 -o idx8 idx8.c -lEGL -lGLESv2 */
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <stdio.h>
#define W 32
static GLuint sh(GLenum t, const char *s) { GLuint o = glCreateShader(t); glShaderSource(o, 1, &s, 0); glCompileShader(o); return o; }
static int fails;
static void check(const char *name) {
  unsigned char px[4]; glReadPixels(W / 2, W / 2, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, px);
  int bad = px[0] != 255 || px[1] != 128 || px[3] != 255; fails += bad;
  printf("%-44s %s got %3d %3d %3d %3d\n", name, bad ? "FAIL" : "ok  ", px[0], px[1], px[2], px[3]);
}
int main(void) {
  EGLDisplay d = eglGetPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, 0); eglInitialize(d, 0, 0);
  EGLint xa[] = {EGL_CONTEXT_MAJOR_VERSION, 3, EGL_NONE}; eglBindAPI(EGL_OPENGL_ES_API);
  eglMakeCurrent(d, EGL_NO_SURFACE, EGL_NO_SURFACE, eglCreateContext(d, EGL_NO_CONFIG_KHR, EGL_NO_CONTEXT, xa));
  /* FBO only, so no config (Mesa 26.3 on Fedora 45 offers no ES3 surfaceless config) */
  if (!glGetString(GL_RENDERER)) { puts("FAIL no GL context"); return 2; }
  printf("GL_RENDERER: %s\n", glGetString(GL_RENDERER));
  GLuint fbo, rb; glGenRenderbuffers(1, &rb); glBindRenderbuffer(GL_RENDERBUFFER, rb); glRenderbufferStorage(GL_RENDERBUFFER, GL_RGBA8, W, W);
  glGenFramebuffers(1, &fbo); glBindFramebuffer(GL_FRAMEBUFFER, fbo); glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, rb);
  glViewport(0, 0, W, W);
  GLuint p = glCreateProgram();
  glAttachShader(p, sh(GL_VERTEX_SHADER, "#version 300 es\nin vec2 pos; void main(){ gl_Position = vec4(pos,0,1); }"));
  glAttachShader(p, sh(GL_FRAGMENT_SHADER, "#version 300 es\nprecision mediump float; out vec4 o; void main(){ o = vec4(1,.5,0,1); }"));
  glBindAttribLocation(p, 0, "pos"); glLinkProgram(p); glUseProgram(p);
  /* Cogl's quad layout: 4 vertices per quad, indices 0,1,2, 0,2,3 */
  static const float quad[] = {-1, -1, 1, -1, 1, 1, -1, 1};
  GLuint vb; glGenBuffers(1, &vb); glBindBuffer(GL_ARRAY_BUFFER, vb); glBufferData(GL_ARRAY_BUFFER, sizeof quad, quad, GL_STATIC_DRAW);
  glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 0, 0); glEnableVertexAttribArray(0);
  static const unsigned char i8[] = {0, 1, 2, 0, 2, 3};
  static const unsigned short i16[] = {0, 1, 2, 0, 2, 3};
  static const unsigned int i32[] = {0, 1, 2, 0, 2, 3};
  GLuint eb; glGenBuffers(1, &eb);
  glClearColor(0, 0, 0, 0);

  glClear(GL_COLOR_BUFFER_BIT); glDrawArrays(GL_TRIANGLE_FAN, 0, 4); check("glDrawArrays TRIANGLE_FAN (control)");

  glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, eb); glBufferData(GL_ELEMENT_ARRAY_BUFFER, sizeof i16, i16, GL_STATIC_DRAW);
  glClear(GL_COLOR_BUFFER_BIT); glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_SHORT, 0); check("glDrawElements UNSIGNED_SHORT (EBO)");
  glBufferData(GL_ELEMENT_ARRAY_BUFFER, sizeof i32, i32, GL_STATIC_DRAW);
  glClear(GL_COLOR_BUFFER_BIT); glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_INT, 0); check("glDrawElements UNSIGNED_INT (EBO)");
  glBufferData(GL_ELEMENT_ARRAY_BUFFER, sizeof i8, i8, GL_STATIC_DRAW);
  glClear(GL_COLOR_BUFFER_BIT); glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_BYTE, 0); check("glDrawElements UNSIGNED_BYTE (EBO)");
  glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
  glClear(GL_COLOR_BUFFER_BIT); glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_BYTE, i8); check("glDrawElements UNSIGNED_BYTE (client array)");
  printf("%s\n", fails ? "SOME FAILED" : "ALL OK");
  return fails != 0;
}
