#include <stdbool.h>
#include <stddef.h>
void splash_menu(void), splash_show(const char *), splash_say(const char *), splash_lift(void), splash_toggle(void);
bool splash_up(void), splash_desktop(const void *p, size_t row, int w, int h);
