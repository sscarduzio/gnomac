D = dep
export PKG_CONFIG_PATH = $(CURDIR)/dep/pfx/lib/pkgconfig:/opt/homebrew/lib/pkgconfig
win: win.m krun hv.plist
	clang -O2 -fobjc-arc -Wno-unused -o $@ win.m -I$(D)/libkrun/include -L$(D)/libkrun/target/release -lkrun -framework AppKit -framework Metal -framework QuartzCore -framework IOSurface -framework AudioToolbox
	install_name_tool -change libkrun.2.dylib $(CURDIR)/$(D)/libkrun/target/release/libkrun.dylib $@
	codesign -f -s - --entitlements hv.plist $@
krun:
	cd $(D)/libkrun && cargo build --release -p libkrun --features blk,net,gpu-virglrenderer,input,ffi
.PHONY: krun
