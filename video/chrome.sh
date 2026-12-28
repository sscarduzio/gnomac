export $(cat /etc/environment | xargs); pkill -f /tmp/crp; sleep 1; rm -rf /tmp/crp
echo "<body style='margin:0;background:#000'><video id=v src=$1 autoplay loop muted style='width:100vw;height:100vh'></video>" > /tmp/c.html
setsid env -u DISPLAY google-chrome --user-data-dir=/tmp/crp --no-first-run --password-store=basic --ozone-platform=wayland --remote-debugging-port=9346 --remote-allow-origins='*' --enable-logging=stderr --vmodule='*vaapi*=2,*video_decoder*=2' $2 --app=file:///tmp/c.html > /tmp/crp.log 2>&1 </dev/null &
sleep 8; grep -iE "vaapi|va_|vulkan|gl_impl|gpu|libva" /tmp/crp.log | cut -c1-230 | head -${3:-14}
