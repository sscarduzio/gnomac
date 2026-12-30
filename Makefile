D = dep
# no names of folders of this Mac in the library, and the same compiler everywhere
export RUSTFLAGS = --remap-path-prefix=$(HOME)=/home --remap-path-prefix=$(CURDIR)=/gnomac
export RUSTUP_TOOLCHAIN = 1.100.1
export MACOSX_DEPLOYMENT_TARGET = 26.0
export PKG_CONFIG_PATH = $(CURDIR)/dep/pfx/lib/pkgconfig:/opt/homebrew/lib/pkgconfig
win: win.m clip.m camera.m splash.m capture.m wall.c splash.h capture.h wall.h krun hv.plist
	clang -O2 -fobjc-arc -Wno-unused -o $@ win.m clip.m camera.m splash.m capture.m wall.c -I$(D)/libkrun/include -L$(D)/libkrun/target/release -lkrun -Wl,-headerpad_max_install_names -framework AppKit -framework Carbon -framework Metal -framework QuartzCore -framework IOSurface -framework AVFoundation -framework CoreMedia -framework CoreVideo
	install_name_tool -change libkrun.2.dylib $(CURDIR)/$(D)/libkrun/target/release/libkrun.dylib $@
	codesign -f -s - --entitlements hv.plist $@
# not stripped: rust-objcopy misaligns the string table and Apple's linker then refuses the library
krun:
	cd $(D)/libkrun && CARGO_PROFILE_RELEASE_STRIP=none cargo build --locked --release -p libkrun --features blk,net,gpu-virglrenderer,input,ffi
.PHONY: krun
