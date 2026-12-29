-- Gnomac: the screen is the window on the Mac, with its size, rate and scale. Hyprland reads a screen's modes only when it is plugged in, and this one
-- changes when the window is resized: gnomac-screen.service then calls this again. A choice in Omarchy's display panel still wins
local function read(file, what)
  local f = io.open(file, "rb")
  local s = f and f:read(what) or ""
  if f then f:close() end
  return s
end

function gnomac_screen()
  for card = 0, 2 do
    local dir = "/sys/class/drm/card" .. card .. "-Virtual-1/"
    local w, h = read(dir .. "modes", "*l"):match("^(%d+)x(%d+)")
    if w then
      local edid, rate, scale = read(dir .. "edid", 128), 60, 2
      if #edid == 128 then
        local function at(i) return edid:byte(i + 1) end
        local function high(i) return math.floor(at(i) / 16) * 256 end -- the first timing's sizes: 8 bits here, 4 more there
        local function low(i) return at(i) % 16 * 256 end
        local clock, mm = (at(54) + at(55) * 256) * 10000, at(66) + high(68)
        local total = (at(56) + high(58) + at(57) + low(58)) * (at(59) + high(61) + at(60) + low(61))
        if clock > 0 and total > 0 then rate = math.floor(clock / total + 0.5) end
        if mm > 0 then scale = math.max(1, math.floor(w * 25.4 / mm / 96 + 0.5)) end
      end
      hl.monitor({ output = "Virtual-1", mode = w .. "x" .. h .. "@" .. rate, position = "auto", scale = scale })
      hl.env("GDK_SCALE", tostring(scale))
      if o.monitor_settings then o.monitor_settings.apply(true) end
      return
    end
  end
end

gnomac_screen()

-- Two fingers sideways go as far as on the Mac; Omarchy slows touchpads down to 0.4, too little to go back in Chrome
hl.device({ name = "gnomac-touchpad", scroll_factor = 1 })

-- Cmd-Space, Omarchy's key for its menu, is Spotlight's on the Mac unless Linux has the Mac's shortcuts (in full screen, with a permission)
-- It takes the key from dictation, which would start as well; that keeps the right Option key (held) and Ctrl-Option-Space
o.rebind("ALT + SPACE", "Omarchy menu", { menu = "root" })

-- The Mac's layout (prefs.sh): where / and . need Shift, Omarchy takes the key instead, but it knows only layouts of its own by name
local layouts = require("default.hypr.keyboard").selected().XKBLAYOUT or ""
local layout = layouts:match("mac_%w")
local typed = layout and read("/etc/xkb/symbols/" .. layout, "*a") or ""
if typed ~= "" and not typed:find("[ U002F", 1, true) then
  o.bind("SUPER + code:61", "Monitor scaling up", "omarchy-hyprland-monitor-scaling up")
  o.bind("SUPER + ALT + code:61", "Monitor scaling down", "omarchy-hyprland-monitor-scaling down")
end
if typed ~= "" and not typed:find("[ U002E", 1, true) then o.bind("SUPER + CTRL + code:60", "Transcode", "omarchy-transcode") end
-- Greek, Russian: it is the second layout, after one with Latin letters for Hyprland's own keys
if layouts:find("^us,mac_") then hl.exec_cmd("sleep 1; hyprctl switchxkblayout all 1") end
