D = dep
export PKG_CONFIG_PATH = $(CURDIR)/dep/pfx/lib/pkgconfig:/opt/homebrew/lib/pkgconfig
win: win.m clip.m splash.m splash.h krun hv.plist
	clang -O2 -fobjc-arc -Wno-unused -o $@ win.m clip.m splash.m -I$(D)/libkrun/include -L$(D)/libkrun/target/release -lkrun -Wl,-headerpad_max_install_names -framework AppKit -framework Metal -framework QuartzCore -framework IOSurface
	install_name_tool -change libkrun.2.dylib $(CURDIR)/$(D)/libkrun/target/release/libkrun.dylib $@
	codesign -f -s - --entitlements hv.plist $@
# not stripped: rust-objcopy misaligns the string table and Apple's linker then refuses the library
krun:
	cd $(D)/libkrun && CARGO_PROFILE_RELEASE_STRIP=none cargo build --release -p libkrun --features blk,net,gpu-virglrenderer,input,ffi
.PHONY: krun
