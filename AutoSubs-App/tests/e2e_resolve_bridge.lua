-- End-to-end Resolve Free 21.1 / 21.1.2 bridge, timecode & sandbox test suite.
--
-- Run from repo root or AutoSubs-App:
--   luajit AutoSubs-App/tests/e2e_resolve_bridge.lua
--
-- Tests:
--   1. Resolve Free 21.1/21.1.2 sandbox compliance (no io, ffi, package,
--      require, loadfile, dofile, os.execute, bmd.readdir, SavePrefs, LoadPrefs,
--      or UIManager access) through the real bundled bootstrap + StartServer()
--      file-mailbox loop (`fu:OpenFile` + `ReadLine`/`WriteLine` + base64).
--   2. Every core handler end-to-end:
--      Ping, GetVersion, GetTimelineInfo, ExportAudio, GetExportProgress,
--      CancelExport, AddSubtitles (mid-timeline per-segment macroSettings +
--      styleOverrides + speaker.styleOverrides + bilingual secondaryText +
--      UTF-8 round-trip + dead-handle retry + conflict handling + Text+ safety),
--      BatchApplyStyle, AddMarkers (silence/filler markers), OpenPresetEdit,
--      SavePresetEdit, CancelPresetEdit.
--   3. Full 10-entry timecode & framerate matrix (23.976, 24, 25, 29.97 DF,
--      29.97 NDF, 30, 50, 59.94 DF, 59.94 NDF, 60 fps): start offsets,
--      non-zero timeline start TC, SMPTE drop-frame boundaries, round-trip
--      accuracy, negative/edge frame bounds, invalid fps handling.
--   4. caption_style.lua & font_fallback.lua safety and edge-case checks.
--   5. Static sandbox audit across all modules in resources/modules/.

-- Capture host APIs before entering the simulated Resolve 21.1.2 sandbox.
local host_io = io
local host_loadfile = loadfile
local host_os = os
local host_rawget = rawget

local SCRIPT_DIR = (arg and arg[0] and arg[0]:match("(.*/)")) or "./"
local MODULES_DIR = SCRIPT_DIR .. "../src-tauri/resources/modules"
local MODULE_NAMES = {
    "autosubs_core",
    "bootstrap",
    "caption_style",
    "caption_template_version",
    "dkjson",
    "font_fallback",
    "resolve_env",
    "timecode",
    "version",
}

local function read_host_file(path)
    local f = assert(host_io.open(path, "rb"), "cannot open " .. path)
    local content = f:read("*a")
    f:close()
    return content
end

-- Load raw module source strings (simulating AutoSubs.bundled.lua).
local MODULE_SOURCES = {}
for _, name in ipairs(MODULE_NAMES) do
    MODULE_SOURCES[name] = read_host_file(MODULES_DIR .. "/" .. name .. ".lua")
end

-- ---------------------------------------------------------------------------
-- Tiny assertion harness
-- ---------------------------------------------------------------------------
local PASS, FAIL = 0, 0
local function check(cond, label, extra)
    if cond then
        PASS = PASS + 1
    else
        FAIL = FAIL + 1
        print("  FAIL: " .. label .. (extra and (" -> " .. tostring(extra)) or ""))
    end
end

local function section(name)
    print("\n=== " .. name .. " ===")
end

-- Pure-Lua base64 decoder (matches bootstrap.lua's encoder).
local B64_LOOKUP = {}
do
    local chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    for i = 1, #chars do
        B64_LOOKUP[chars:sub(i, i)] = i - 1
    end
end
local function base64_decode(data)
    local out = {}
    local buf, bits = 0, 0
    for i = 1, #data do
        local ch = data:sub(i, i)
        if ch == "=" then break end
        local val = B64_LOOKUP[ch]
        if val then
            buf = buf * 64 + val
            bits = bits + 6
            if bits >= 8 then
                bits = bits - 8
                local div = 2 ^ bits
                local byte = math.floor(buf / div)
                buf = buf % div
                out[#out + 1] = string.char(byte)
            end
        end
    end
    return table.concat(out)
end

-- Unescape Resolve bridge's \uE0xx private-use raw-byte markers back to UTF-8.
local function unescape_bridge_bytes(s)
    return (s:gsub("\\u[eE]0(%x%x)", function(hex)
        return string.char(tonumber(hex, 16))
    end))
end

local dkjson = assert(load(MODULE_SOURCES.dkjson, "=dkjson"))()

-- ---------------------------------------------------------------------------
-- Suite 1: Static Resolve Free 21.1/21.1.2 sandbox audit
-- ---------------------------------------------------------------------------
section("1. Static Resolve Free 21.1/21.1.2 sandbox audit")
do
    local forbidden = {
        { pattern = "[^%w_]io%.", label = "io.*" },
        { pattern = "[^%w_]ffi%.", label = "ffi.*" },
        { pattern = "[^%w_]package%.", label = "package.*" },
        { pattern = "[^%w_]require%s*%(", label = "require()" },
        { pattern = "[^%w_]dofile%s*%(", label = "dofile()" },
        { pattern = "[^%w_]os%.execute", label = "os.execute" },
        { pattern = "[^%w_]bmd%.readdir", label = "bmd.readdir" },
        { pattern = "[^%w_]bmd%.readfile", label = "bmd.readfile" },
        { pattern = "bmd%.openfileexternal", label = "bmd.openfileexternal" },
        { pattern = "UIManager", label = "UIManager" },
        { pattern = ":Render%s*%(", label = "Composition:Render()" },
        { pattern = ":Execute%s*%(", label = "fusion:Execute()" },
    }
    for _, name in ipairs(MODULE_NAMES) do
        local src = MODULE_SOURCES[name]
        -- Strip Lua comments (block and line) before checking.
        local stripped = src:gsub("%-%-%[(=*)%[.-%]%1%]", "")
        stripped = stripped:gsub("%-%-[^\n]*", "")
        for _, rule in ipairs(forbidden) do
            local hit = ("\n" .. stripped):match(rule.pattern)
            check(hit == nil, name .. ".lua has no " .. rule.label, tostring(hit))
        end
    end
end

-- ---------------------------------------------------------------------------
-- Suite 2: Timecode & framerate matrix (timecode.lua)
-- ---------------------------------------------------------------------------
section("2. Timecode & framerate matrix (10 rates)")
do
    local tc = assert(load(MODULE_SOURCES.timecode, "=timecode"))()

    local matrix = {
        { name = "23.976",    fps = 23.976, drop = false, sep = ":", nom = 24 },
        { name = "24",        fps = 24,     drop = false, sep = ":", nom = 24 },
        { name = "25",        fps = 25,     drop = false, sep = ":", nom = 25 },
        { name = "29.97 DF",  fps = 29.97,  drop = true,  sep = ";", nom = 30 },
        { name = "29.97 NDF", fps = 29.97,  drop = false, sep = ":", nom = 30 },
        { name = "30",        fps = 30,     drop = false, sep = ":", nom = 30 },
        { name = "50",        fps = 50,     drop = false, sep = ":", nom = 50 },
        { name = "59.94 DF",  fps = 59.94,  drop = true,  sep = ";", nom = 60 },
        { name = "59.94 NDF", fps = 59.94,  drop = false, sep = ":", nom = 60 },
        { name = "60",        fps = 60,     drop = false, sep = ":", nom = 60 },
    }

    for _, entry in ipairs(matrix) do
        local fps, drop, sep, nom = entry.fps, entry.drop, entry.sep, entry.nom
        local dropped = (drop and (nom == 30 and 2 or 4)) or 0
        local frames_per_10m = drop and (nom * 600 - dropped * 9) or (nom * 600)
        local day_frames = frames_per_10m * 144

        -- Check separator and round-trip on key offsets.
        local offsets = {
            0, 1, nom - 1, nom,
            nom * 60 - 1, nom * 60, nom * 60 + 1,
            frames_per_10m - 1, frames_per_10m, frames_per_10m + 1,
            frames_per_10m * 6,        -- 01:00:00 (non-zero timeline start)
            frames_per_10m * 6 + 1234, -- offset from 1h start
            frames_per_10m * 60,       -- 10:00:00
            day_frames - 1,            -- last frame before 24h wrap
        }
        local ok_all = true
        local first_err
        for _, f in ipairs(offsets) do
            local s = tc.timecode_from_frame(f, fps, drop)
            local got_sep = s:match("^%d%d:%d%d:%d%d([:;])%d%d$")
            if got_sep ~= sep then
                ok_all = false
                first_err = entry.name .. " wrong sep for " .. f .. ": " .. s
                break
            end
            local back = tc.frame_from_timecode(s, fps)
            if back ~= f then
                ok_all = false
                first_err = entry.name .. " round-trip " .. f .. " -> " .. s .. " -> " .. back
                break
            end
        end
        check(ok_all, entry.name .. " key offsets round-trip", first_err)

        -- Non-zero timeline start TC round-trip (e.g. 01:00:00:00 / 01:00:00;00).
        local start_tc = "01:00:00" .. sep .. "00"
        local start_frame = tc.frame_from_timecode(start_tc, fps)
        check(tc.timecode_from_frame(start_frame, fps, drop) == start_tc,
            entry.name .. " non-zero 1h start TC round-trip")
        check(start_frame == frames_per_10m * 6,
            entry.name .. " non-zero 1h start frame exact", tostring(start_frame))

        -- 24h wraparound.
        check(tc.timecode_from_frame(day_frames, fps, drop) == ("00:00:00" .. sep .. "00"),
            entry.name .. " 24h wraparound")

        -- Negative frame bounds wrap cleanly modulo 24h.
        local neg_ok = true
        local neg_err
        for _, nf in ipairs({ -1, -2, -nom, -nom * 60, -frames_per_10m }) do
            local s = tc.timecode_from_frame(nf, fps, drop)
            local back = tc.frame_from_timecode(s, fps)
            local expected = nf % day_frames
            if back ~= expected then
                neg_ok = false
                neg_err = "nf=" .. nf .. " tc=" .. s .. " back=" .. back .. " exp=" .. expected
                break
            end
        end
        check(neg_ok, entry.name .. " negative frame bounds wrap cleanly", neg_err)
    end

    -- Exact SMPTE drop-frame skip assertions.
    check(tc.timecode_from_frame(1799, 29.97, true) == "00:00:59;29", "29.97 DF frame 1799")
    check(tc.timecode_from_frame(1800, 29.97, true) == "00:01:00;02", "29.97 DF skips ;00/;01 at 1m")
    check(tc.timecode_from_frame(17981, 29.97, true) == "00:09:59;29", "29.97 DF frame 17981")
    check(tc.timecode_from_frame(17982, 29.97, true) == "00:10:00;00", "29.97 DF keeps ;00 at 10m")

    check(tc.timecode_from_frame(3599, 59.94, true) == "00:00:59;59", "59.94 DF frame 3599")
    check(tc.timecode_from_frame(3600, 59.94, true) == "00:01:00;04", "59.94 DF skips ;00-;03 at 1m")
    check(tc.timecode_from_frame(35963, 59.94, true) == "00:09:59;59", "59.94 DF frame 35963")
    check(tc.timecode_from_frame(35964, 59.94, true) == "00:10:00;00", "59.94 DF keeps ;00 at 10m")

    -- Drop-frame flag on non-NTSC rates (24, 25, 30, 50, 60) must NOT corrupt frames.
    check(tc.timecode_from_frame(1442, 24, true) == "00:01:00:02", "drop=true ignored on 24fps")
    check(tc.timecode_from_frame(1502, 25, true) == "00:01:00:02", "drop=true ignored on 25fps")
    check(tc.timecode_from_frame(1802, 30, true) == "00:01:00:02", "drop=true ignored on 30fps")
    check(tc.frame_from_timecode("00:01:00;02", 24) == 1442, "';' ignored on 24fps parse")

    -- Exhaustive DF minute-boundary sweep across 12 minutes for both 29.97 & 59.94.
    for _, fps in ipairs({ 29.97, 59.94 }) do
        local nom = math.floor(fps + 0.5)
        local dropped = (nom == 30) and 2 or 4
        local limit = (nom * 600 - dropped * 9) + nom * 120
        local errs = 0
        for f = 0, limit do
            if tc.frame_from_timecode(tc.timecode_from_frame(f, fps, true), fps) ~= f then
                errs = errs + 1
            end
        end
        check(errs == 0, "exhaustive 12m DF round-trip @" .. tostring(fps), "errs=" .. errs)
    end

    -- Invalid fps & malformed timecode raise clean errors instead of producing nan/garbage.
    check(not pcall(tc.timecode_from_frame, 100, 0, false), "fps=0 errors in timecode_from_frame")
    check(not pcall(tc.timecode_from_frame, 100, nil, false), "fps=nil errors in timecode_from_frame")
    check(not pcall(tc.frame_from_timecode, "00:00:00:00", 0), "fps=0 errors in frame_from_timecode")
    check(not pcall(tc.frame_from_timecode, "bad-tc", 24), "malformed TC errors")

    -- timecode_from_frame_auto matrix.
    check(tc.timecode_from_frame_auto(1800, 29.97, "1") == "00:01:00;02", "auto DF string '1'")
    check(tc.timecode_from_frame_auto(1800, 29.97, 1) == "00:01:00;02", "auto DF number 1")
    check(tc.timecode_from_frame_auto(1800, 29.97, true) == "00:01:00;02", "auto DF bool true")
    check(tc.timecode_from_frame_auto(1800, 29.97, "0") == "00:01:00:00", "auto NDF string '0'")
    check(tc.timecode_from_frame_auto(1800, 29.97, 0) == "00:01:00:00", "auto NDF number 0")
    check(tc.timecode_from_frame_auto(1800, 29.97, false) == "00:01:00:00", "auto NDF bool false")
    check(tc.timecode_from_frame_auto(1800, 29.97, nil) == "00:01:00;02", "auto DF fallback nil on 29.97")
    check(tc.timecode_from_frame_auto(1800, 23.976, nil) == "00:01:15:00", "auto NDF fallback nil on 23.976")
    check(tc.is_ntsc_fractional(29.97) == true, "29.97 is NTSC fractional")
    check(tc.is_ntsc_fractional(59.94) == true, "59.94 is NTSC fractional")
    check(tc.is_ntsc_fractional(119.88) == true, "119.88 is NTSC fractional")
    check(tc.is_ntsc_fractional(23.976) == false, "23.976 is not DF NTSC fractional")
end

-- ---------------------------------------------------------------------------
-- Suite 3: caption_style.lua edge cases & security checks
-- ---------------------------------------------------------------------------
section("3. caption_style.lua edge cases & security")
do
    local cs = assert(load(MODULE_SOURCES.caption_style, "=caption_style"))()
    check(cs.hex_to_rgb("#FF0080") ~= nil, "hex_to_rgb parses #RRGGBB")
    check(cs.hex_to_rgb("00ff00").Green == 1, "hex_to_rgb parses RRGGBB without #")
    check(cs.hex_to_rgb("not-a-color") == nil, "hex_to_rgb rejects invalid string")
    check(cs.hex_to_rgb(nil) == nil, "hex_to_rgb safely handles nil")
    check(cs.hex_to_rgb(12345) == nil, "hex_to_rgb safely handles number")

    -- Third-party template whose root tool happens to be named "AutoSubs" MUST
    -- still resolve to "textplus" so untrusted helper code is never executed.
    local fakeComp = { FindTool = function(_, n) return n == "AutoSubs" and {} or nil end }
    check(cs.kind_of(fakeComp, "My Custom Title") == "textplus",
        "kind_of blocks non-AutoSubs template with AutoSubs tool")
    check(cs.kind_of(fakeComp, "AutoSubs Caption 2026-09-17") == "autosubs",
        "kind_of recognizes versioned AutoSubs Caption")
    check(cs.kind_of(fakeComp, "AutoSubs Caption") == "autosubs",
        "kind_of recognizes display name AutoSubs Caption")

    -- UTF-8 word timing indices (2-char CJK + ASCII).
    local wt = cs.word_timing({
        { word = "日本", start = 1.0, ["end"] = 1.5 },
        { word = "ok",   start = 1.5, ["end"] = 2.0 },
    }, 24, 1.0)
    check(wt[1].startIndex == 0 and wt[1].endIndex == 1, "UTF-8 word 1 char indices",
        tostring(wt[1].startIndex) .. ".." .. tostring(wt[1].endIndex))
    check(wt[2].startIndex == 2 and wt[2].endIndex == 3, "UTF-8 word 2 char indices",
        tostring(wt[2].startIndex) .. ".." .. tostring(wt[2].endIndex))
    check(wt[1].startFrame == 0 and wt[1].endFrame == 12, "word 1 frame offsets")

    -- Missing/invalid GetInputValues/SetInputValues helpers error cleanly.
    check(not pcall(cs.read, { GetData = function() return nil end }), "read errors when helper missing")
    check(not pcall(cs.read, { GetData = function() return "this is invalid lua ((" end }), "read errors on bad helper syntax")
    check(not pcall(cs.write, {}, { GetData = function() return "" end }, { FontSize = 0.1 }), "write errors when helper missing")
end

-- ---------------------------------------------------------------------------
-- Suite 4: Full Resolve Free 21.1.2 mock + bundled bootstrap + StartServer E2E
-- ---------------------------------------------------------------------------
section("4. Full Resolve Free 21.1.2 mailbox E2E (all handlers)")

-- Virtual filesystem backing fu:OpenFile(path, mode) & bmd.fileexists(path).
local vfs = {}
local function make_open_file(path, mode)
    if mode == 1 then -- FILE_MODE_READ
        local content = vfs[path]
        if type(content) ~= "string" then return nil end
        local pos = 1
        return {
            ReadLine = function()
                if pos > #content then return nil end
                local nl = content:find("\n", pos, true)
                local line
                if nl then
                    line = content:sub(pos, nl)
                    pos = nl + 1
                else
                    line = content:sub(pos)
                    pos = #content + 1
                end
                -- Simulate Resolve 21.1.2's 65535-byte ReadLine truncation cap.
                if #line > 65535 then
                    line = line:sub(1, 65535)
                end
                return line
            end,
            Close = function() end,
        }
    elseif mode == 2 then -- FILE_MODE_WRITE
        local buf = {}
        return {
            WriteLine = function(_, text)
                buf[#buf + 1] = tostring(text) .. "\n"
                return true
            end,
            Write = function()
                -- On 21.1.2 Write(string) silently writes nothing.
                return false
            end,
            Close = function()
                vfs[path] = table.concat(buf)
                return true
            end,
        }
    end
    return nil
end

-- FusionComp + Tool mock with InputKeys (matching Resolve/Fusion macro API).
local GETTER_SNIPPET = [[
return function(tool)
    local out = {}
    for _, key in ipairs(tool.InputKeys or {}) do
        out[key] = tool._inputs[key]
    end
    return out
end
]]

local SETTER_SNIPPET = [[
return function(comp, tool, settings)
    for k, v in pairs(settings) do
        tool._inputs[k] = v
    end
    tool.__lastWrite = settings
    return true
end
]]

local function make_tool(kind)
    local tool = {
        InputKeys = {
            "Font", "Style", "FontSize",
            "FillEnabled", "FillColorRed", "FillColorGreen", "FillColorBlue",
            "OutlineEnabled", "BackgroundEnabled", "HighlightColorRed",
        },
        _inputs = {
            Font = "Arial Rounded MT Bold",
            Style = "Regular",
            FontSize = 0.08,
            FillEnabled = 1,
            FillColorRed = 1,
            FillColorGreen = 1,
            FillColorBlue = 1,
        },
        _data = {},
    }
    if kind == "autosubs" then
        tool._data.GetInputValues = GETTER_SNIPPET
        tool._data.SetInputValues = SETTER_SNIPPET
    end
    function tool:SetInput(k, v) self._inputs[k] = v end
    function tool:GetInput(k) return self._inputs[k] end
    function tool:SetData(k, v) self._data[k] = v end
    function tool:GetData(k) return self._data[k] end
    return tool
end

local function make_comp(kind, fps)
    local comp = {
        tools = {
            Template = make_tool("textplus"),
            CharacterLevelStyling1 = make_tool("textplus"),
        },
        _fps = tostring(fps or 24),
    }
    if kind == "autosubs" then
        comp.tools.AutoSubs = make_tool("autosubs")
    end
    function comp:FindTool(name) return self.tools[name] end
    function comp:FindToolByID(id)
        if id == "TextPlus" then return self.tools.Template end
    end
    function comp:GetPrefs(k)
        if k == "Comp.FrameFormat.Rate" then return self._fps end
    end
    function comp:Render()
        error("FORBIDDEN: Composition:Render() must never be called from the bridge!")
    end
    return comp
end

local function dead_handle()
    return setmetatable({}, { __index = function() return function() return nil end end })
end

local next_item_uid = 0
local function make_item(s, e, comp)
    next_item_uid = next_item_uid + 1
    local uid = "item-" .. next_item_uid
    local item = {
        _uid = uid,
        _start = s,
        _end = e,
        _comp = comp,
        _color = nil,
        _markers = {},
        _name = "clip-" .. uid,
    }
    function item:GetStart() return self._start end
    function item:GetEnd() return self._end end
    function item:GetUniqueId() return self._uid end
    function item:GetName() return self._name end
    function item:GetFusionCompCount() return self._comp and 1 or 0 end
    function item:GetFusionCompByIndex(i) return i == 1 and self._comp or nil end
    function item:SetClipColor(c) self._color = c end
    function item:AddMarker(frame, color, name, note, duration, customData)
        self._markers[frame] = {
            color = color, name = name, note = note,
            duration = duration, customData = customData,
        }
        return true
    end
    function item:GetMarkerByCustomData(customData)
        for _, m in pairs(self._markers) do
            if m.customData == customData then return m end
        end
        return nil
    end
    function item:GetMarkers() return self._markers end
    return item
end

local function make_timeline(opts)
    opts = opts or {}
    local tl = {
        _name = opts.name or "E2E Timeline",
        _uid = opts.uid or "tl-1",
        frameRate = opts.frameRate or 24,
        dropFrame = opts.dropFrame or "0",
        startFrame = opts.startFrame or 0,
        endFrame = opts.endFrame or (opts.frameRate or 24) * 120,
        videoTracks = {},
        audioTracks = {},
        markers = {},
        timecodes = {},
        currentTimecode = opts.currentTimecode or "00:00:00:00",
        markInOut = opts.markInOut,
        addTrackWorks = opts.addTrack ~= false,
    }
    for i = 1, (opts.videoTrackCount or 1) do
        tl.videoTracks[i] = { name = "Video " .. i, locked = false, enabled = true, items = {} }
    end
    for i = 1, (opts.audioTrackCount or 1) do
        tl.audioTracks[i] = { name = "Audio " .. i, locked = false, enabled = true, items = {} }
    end

    local function tracks_of(kind)
        return kind == "audio" and tl.audioTracks or tl.videoTracks
    end

    function tl:GetName() return self._name end
    function tl:GetUniqueId() return self._uid end
    function tl:GetStartFrame() return self.startFrame end
    function tl:GetEndFrame() return self.endFrame end
    function tl:GetStartTimecode() return self.startTimecode or "00:00:00:00" end
    function tl:GetCurrentTimecode() return self.currentTimecode end
    function tl:SetCurrentTimecode(tc)
        self.currentTimecode = tc
        self.timecodes[#self.timecodes + 1] = tc
        return true
    end
    function tl:GetSetting(k)
        if k == "timelineFrameRate" then return tostring(self.frameRate) end
        if k == "timelineDropFrameTimecode" then return self.dropFrame end
    end
    function tl:GetTrackCount(kind) return #tracks_of(kind) end
    function tl:GetTrackName(kind, idx)
        local t = tracks_of(kind)[idx]
        return t and t.name or nil
    end
    function tl:SetTrackName(kind, idx, name)
        local t = tracks_of(kind)[idx]
        if not t then return false end
        t.name = name
        return true
    end
    function tl:AddTrack(kind)
        if not self.addTrackWorks then return false end
        local list = tracks_of(kind)
        list[#list + 1] = { name = (kind == "audio" and "Audio " or "Video ") .. (#list + 1), locked = false, enabled = true, items = {} }
        return true
    end
    function tl:DeleteTrack(kind, idx)
        table.remove(tracks_of(kind), idx)
        return true
    end
    function tl:GetIsTrackLocked(kind, idx)
        local t = tracks_of(kind)[idx]
        return t and t.locked or false
    end
    function tl:SetTrackLock(kind, idx, locked)
        local t = tracks_of(kind)[idx]
        if t then t.locked = locked end
        return true
    end
    function tl:GetIsTrackEnabled(kind, idx)
        local t = tracks_of(kind)[idx]
        return t ~= nil and t.enabled ~= false
    end
    function tl:SetTrackEnable(kind, idx, en)
        local t = tracks_of(kind)[idx]
        if not t then return false end
        t.enabled = en
        return true
    end
    function tl:GetItemListInTrack(kind, idx)
        local t = tracks_of(kind)[idx]
        if not t then return {} end
        local out = {}
        for _, it in ipairs(t.items) do out[#out + 1] = it end
        return out
    end
    function tl:GetItemsInTrack(kind, idx)
        local t = tracks_of(kind)[idx]
        if not t or #t.items == 0 then return nil end
        local out = {}
        for i, it in ipairs(t.items) do out[i] = it end
        return out
    end
    function tl:DeleteClips(items)
        for _, dead in ipairs(items) do
            for _, t in ipairs(self.videoTracks) do
                for i = #t.items, 1, -1 do
                    if t.items[i] == dead or t.items[i]:GetUniqueId() == dead:GetUniqueId() then
                        table.remove(t.items, i)
                    end
                end
            end
        end
        return true
    end
    function tl:AddMarker(frame, color, name, note, duration, customData)
        self.markers[#self.markers + 1] = {
            frame = frame, color = color, name = name,
            note = note, duration = duration, customData = customData,
        }
        return true
    end
    function tl:GetMarkInOut() return self.markInOut end
    function tl:SetMarkInOut() return true end
    function tl:ClearMarkInOut() return true end
    return tl
end

local function make_media_pool(get_tl, opts)
    opts = opts or {}
    local mp = {
        templateFPS = opts.templateFPS or 24,
        onlySingleKeyProps = false,
    }
    local autosubsClip = {
        GetClipProperty = function(_, k)
            if k == nil then
                if mp.onlySingleKeyProps then return nil end
                return { ["Clip Name"] = "AutoSubs Caption 2026-09-17", ["FPS"] = tostring(mp.templateFPS), ["Type"] = "Generator" }
            end
            if k == "Clip Name" then return "AutoSubs Caption 2026-09-17" end
            if k == "FPS" then return tostring(mp.templateFPS) end
            if k == "Type" then return "Generator" end
        end,
        GetUniqueId = function() return "tpl-autosubs" end,
    }
    local thirdPartyClip = {
        GetClipProperty = function(_, k)
            if k == "Clip Name" then return "Third Party Title" end
            if k == "FPS" then return tostring(mp.templateFPS) end
            if k == "Type" then return "Fusion Title" end
        end,
        GetUniqueId = function() return "tpl-3p" end,
    }
    local rootFolder = {
        GetSubFolderList = function() return {} end,
        GetClipList = function() return { autosubsClip, thirdPartyClip } end,
        GetName = function() return "Master" end,
    }
    function mp:GetRootFolder() return rootFolder end
    function mp:GetCurrentFolder() return rootFolder end
    function mp:SetCurrentFolder() return true end
    function mp:ImportFolderFromFile() return nil end
    function mp:AppendToTimeline(clipInfos)
        local tl = get_tl()
        local results = {}
        for i, ci in ipairs(clipInfos) do
            local track = tl.videoTracks[ci.trackIndex]
            local s = ci.recordFrame
            local durTL = math.max(1, math.floor(
                ((ci.endFrame - ci.startFrame) / self.templateFPS) * tl.frameRate + 0.5))
            local e = s + durTL
            local blocked = track == nil or track.locked
            if not blocked then
                for _, it in ipairs(track.items) do
                    if s < it:GetEnd() and e > it:GetStart() then
                        blocked = true
                        break
                    end
                end
            end
            if blocked then
                results[i] = dead_handle()
            else
                local isAutoSubs = ci.mediaPoolItem == autosubsClip
                local comp = make_comp(isAutoSubs and "autosubs" or "textplus", tl.frameRate)
                local item = make_item(s, e, comp)
                track.items[#track.items + 1] = item
                results[i] = item
            end
        end
        return results
    end
    return mp
end

-- Build Resolve 21.1.2 mock project + fusion + mailbox.
local MAILBOX_DIR = "/virtual/dubs/resolve-bridge"
local REQUEST_PATH = MAILBOX_DIR .. "/request.lua"
local ACK_PATH = MAILBOX_DIR .. "/ack.txt"
local RESPONSE_PATH = MAILBOX_DIR .. "/response.txt"

local timelines = {}
local current_tl = make_timeline({ name = "Main Edit", uid = "tl-1", frameRate = 24, audioTrackCount = 2, videoTrackCount = 1 })
timelines[1] = current_tl
current_tl.audioTracks[1].items[1] = make_item(0, 24 * 60, nil)
local current_mp = make_media_pool(function() return current_tl end)

local render_state = {
    jobs = {},
    presets = {},
    rendering = false,
    nextId = 0,
    deletedJobs = {},
    savedPresets = {},
    loadedPresets = {},
    deletedPresets = {},
    formatCodec = { format = "quicktime", codec = "h264" },
    renderMode = 0,
    exportedStills = {},
}

local mock_project = {
    GetName = function() return "DUBS E2E Project" end,
    GetUniqueId = function() return "proj-e2e" end,
    GetMediaPool = function() return current_mp end,
    GetCurrentTimeline = function() return current_tl end,
    GetTimelineCount = function() return #timelines end,
    GetTimelineByIndex = function(_, i) return timelines[i] end,
    IsRenderingInProgress = function() return render_state.rendering end,
    GetRenderJobList = function() return render_state.jobs end,
    AddRenderJob = function()
        render_state.nextId = render_state.nextId + 1
        local id = "job-" .. render_state.nextId
        render_state.jobs[#render_state.jobs + 1] = {
            JobId = id,
            CustomName = "autosubs-exported-audio-e2e.wav",
            OutputFilename = "autosubs-exported-audio-e2e.wav",
            TargetDir = "/virtual/out",
            MarkIn = 0,
            MarkOut = 24 * 60,
            rendering = false,
            pct = 0,
        }
        return id
    end,
    DeleteRenderJob = function(_, id)
        render_state.deletedJobs[#render_state.deletedJobs + 1] = id
        for i, j in ipairs(render_state.jobs) do
            if j.JobId == id then table.remove(render_state.jobs, i); return true end
        end
        return true
    end,
    StartRendering = function(_, id)
        for _, j in ipairs(render_state.jobs) do
            if j.JobId == id then j.rendering = true end
        end
        render_state.rendering = true
        return true
    end,
    StopRendering = function() render_state.rendering = false; return true end,
    GetRenderJobStatus = function(_, id)
        for _, j in ipairs(render_state.jobs) do
            if j.JobId == id then
                return {
                    JobStatus = j.rendering and "Rendering" or (j.status or "Ready"),
                    CompletionPercentage = j.pct or 0,
                    Error = j.err,
                }
            end
        end
        return nil
    end,
    SaveAsNewRenderPreset = function(_, name)
        render_state.presets[name] = true
        render_state.savedPresets[#render_state.savedPresets + 1] = name
        return true
    end,
    LoadRenderPreset = function(_, name)
        if name == "Audio Only" then return true end
        render_state.loadedPresets[#render_state.loadedPresets + 1] = name
        return render_state.presets[name] == true
    end,
    DeleteRenderPreset = function(_, name)
        render_state.deletedPresets[#render_state.deletedPresets + 1] = name
        render_state.presets[name] = nil
        return true
    end,
    SetRenderSettings = function() return true end,
    GetCurrentRenderFormatAndCodec = function() return render_state.formatCodec end,
    SetCurrentRenderFormatAndCodec = function(_, f, c)
        render_state.formatCodec = { format = f, codec = c }
        return true
    end,
    GetCurrentRenderMode = function() return render_state.renderMode end,
    SetCurrentRenderMode = function(_, m) render_state.renderMode = m; return true end,
    ExportCurrentFrameAsStill = function(_, path)
        render_state.exportedStills[#render_state.exportedStills + 1] = path
        vfs[path] = "PNG"
        return true
    end,
}

local fusion_prefs = {}
local fusion_data = {}
local ui_manager_touched = false
local font_list = {
    ["Arial Rounded MT Bold"] = { Regular = true, Bold = true },
    ["Noto Sans JP"] = { Regular = true, Bold = true },
    ["Noto Sans"] = { Regular = true, Bold = true },
    ["Segoe UI"] = { Regular = true, Bold = true },
}
local mock_fusion = setmetatable({
    FontManager = { GetFontList = function() return font_list end },
    GetPrefs = function(_, k) return fusion_prefs[k] end,
    SetPrefs = function(_, k, v) fusion_prefs[k] = v end,
    SetData = function(_, k, v) fusion_data[k] = v end,
    GetData = function(_, k) return fusion_data[k] end,
    OpenFile = function(_, path, mode) return make_open_file(path, mode) end,
    -- NOTE: SavePrefs and LoadPrefs are intentionally NIL (Resolve 21.1.2!).
}, {
    __index = function(_, key)
        if key == "UIManager" then
            ui_manager_touched = true
            error("FORBIDDEN: UIManager accessed on Resolve Free edition!")
        end
        return nil
    end,
})

local mock_resolve = {
    GetProjectManager = function()
        return { GetCurrentProject = function() return mock_project end }
    end,
    Fusion = function() return mock_fusion end,
    OpenPage = function() return true end,
}

-- Request queue fed into the StartServer() mailbox loop inside bmd.wait().
local req_counter = 0
local function encode_request_chunk(id, body)
    -- Use chunked table.concat format for large payloads (> 32 KB) just like resolve_bridge.rs.
    local level = 1
    while body:find("]" .. string.rep("=", level) .. "]", 1, true) do
        level = level + 1
    end
    local eq = string.rep("=", level)
    if #body <= 32768 then
        return string.format("return { id = %q, body = [%s[%s]%s] }\n", id, eq, body, eq)
    end
    local pieces = {}
    local pos = 1
    while pos <= #body do
        local chunk_end = math.min(#body, pos + 32767)
        pieces[#pieces + 1] = string.format("[%s[%s]%s],", eq, body:sub(pos, chunk_end), eq)
        pos = chunk_end + 1
    end
    return string.format("return { id = %q, body = table.concat({\n%s\n}) }\n", id, table.concat(pieces, "\n"))
end

local queue = {}
local active_req = nil
local function enqueue(payload, verify_fn, before_fn)
    req_counter = req_counter + 1
    local id = string.format("%d000%03d", host_os.time(), req_counter % 1000)
    queue[#queue + 1] = { id = id, payload = payload, verify = verify_fn, before = before_fn }
end

local function decode_response_file(expected_id)
    local raw = vfs[RESPONSE_PATH]
    if not raw then return nil, "no response.txt written" end
    raw = raw:gsub("[\r\n]+$", "")
    local id, b64 = raw:match("^([^:]+):(.+)$")
    if id ~= expected_id then
        return nil, "id mismatch: got " .. tostring(id) .. " expected " .. expected_id
    end
    local decoded = unescape_bridge_bytes(base64_decode(b64))
    local parsed, _, jerr = dkjson.decode(decoded, 1, nil)
    if jerr then return nil, "json error: " .. tostring(jerr) end
    return parsed, nil
end

local wait_ticks = 0
local function feed_next_request()
    wait_ticks = wait_ticks + 1
    if wait_ticks > 2000 then
        error("E2E mailbox test exceeded 2000 wait ticks (active="
            .. tostring(active_req and active_req.payload.func)
            .. ", remaining=" .. tostring(#queue) .. ")")
    end
    if active_req then
        local resp_raw = vfs[RESPONSE_PATH]
        local prefix = active_req.id .. ":"
        if resp_raw and resp_raw:sub(1, #prefix) == prefix then
            local ack = (vfs[ACK_PATH] or ""):gsub("[\r\n]+$", "")
            check(ack == active_req.id, active_req.payload.func .. " ack.txt matches id",
                "got=" .. ack .. " expected=" .. active_req.id)
            local resp, err = decode_response_file(active_req.id)
            check(err == nil, active_req.payload.func .. " response decoded", err)
            if active_req.verify and resp then
                active_req.verify(resp)
            end
            active_req = nil
        else
            return
        end
    end
    local next_item = table.remove(queue, 1)
    if not next_item then return end
    if next_item.before then next_item.before() end
    active_req = next_item
    local body = dkjson.encode(next_item.payload)
    vfs[REQUEST_PATH] = encode_request_chunk(next_item.id, body)
end

-- Build the sequence of E2E tests to run inside the real StartServer() loop.
local placed_global_preset = {
    Font = "Arial Rounded MT Bold",
    Style = "Regular",
    FontSize = 0.08,
    FillEnabled = 1,
    FillColorRed = 1,
    FillColorGreen = 1,
    FillColorBlue = 1,
}
local export_pid = nil

-- 4.1 Ping & GetVersion
enqueue({ func = "Ping" }, function(r)
    check(r.message == "Pong", "Ping returns Pong", tostring(r.message))
end)

enqueue({ func = "GetVersion" }, function(r)
    check(r.version == "1.0.2", "GetVersion reports 1.0.2", tostring(r.version))
    check(type(r.captionTemplateVersion) == "string" and r.captionTemplateVersion ~= "",
        "GetVersion reports captionTemplateVersion")
end)

-- 4.2 GetTimelineInfo (non-zero timeline start frame = 01:00:00:00 @ 24fps)
enqueue({ func = "GetTimelineInfo" }, function(r)
    check(r.name == "Main Edit", "GetTimelineInfo name")
    check(r.timelineId == "tl-1", "GetTimelineInfo timelineId")
    check(r.timelineStart == 3600, "GetTimelineInfo non-zero timelineStart=3600s", tostring(r.timelineStart))
    check(r.projectId == "proj-e2e", "GetTimelineInfo projectId")
    check(#r.outputTracks == 2, "GetTimelineInfo outputTracks includes 'Add to New Track' + V1")
    check(#r.inputTracks == 2, "GetTimelineInfo inputTracks has 2 audio tracks")
end, function()
    current_tl.startFrame = 86400
    current_tl.endFrame = 86400 + 24 * 120
    current_tl.audioTracks[1].items[1] = make_item(86400, 86400 + 24 * 60, nil)
end)

-- 4.3 ExportAudio -> GetExportProgress (active + zero-range safe + complete) + CancelExport
enqueue({
    func = "ExportAudio",
    outputDir = "/virtual/out",
    inputTracks = { 1 },
    exportRange = "entire",
}, function(r)
    check(r.started == true, "ExportAudio started", tostring(r.detail or r.message))
    check(type(r.pid) == "string", "ExportAudio returned pid")
    export_pid = r.pid
end, function()
    current_tl.startFrame = 0
    current_tl.endFrame = 24 * 60
    current_tl.audioTracks[1].items[1] = make_item(0, 24 * 60, nil)
end)

enqueue({ func = "GetExportProgress" }, function(r)
    check(r.active == true, "GetExportProgress active while rendering")
    check(type(r.progress) == "number" and r.progress == r.progress, "GetExportProgress numeric (no NaN)")
end)

enqueue({ func = "GetExportProgress" }, function(r)
    check(r.completed == true and r.progress == 100, "GetExportProgress completes at 100%", tostring(r.message))
    check(#render_state.deletedJobs >= 1, "ExportAudio render job cleaned up")
    check(#render_state.loadedPresets >= 1 and #render_state.deletedPresets >= 1,
        "ExportAudio user render preset restored and deleted")
end, function()
    render_state.rendering = false
    for _, j in ipairs(render_state.jobs) do
        if j.JobId == export_pid then j.rendering = false; j.pct = 100; j.status = "Complete" end
    end
end)

enqueue({
    func = "ExportAudio",
    outputDir = "/virtual/out",
    inputTracks = { 1 },
    exportRange = "entire",
}, function(r)
    check(r.started == true, "second ExportAudio started for CancelExport test")
end)

enqueue({ func = "CancelExport" }, function(r)
    check(r.success == true, "CancelExport succeeds", tostring(r.message))
    check(render_state.rendering == false, "CancelExport stops rendering")
end)

-- 4.4 AddSubtitles: per-segment macroSettings mid-timeline switching + bilingual secondaryText + UTF-8
enqueue({
    func = "AddSubtitles",
    filePath = "/virtual/tx.json",
    trackIndex = "1",
    templateName = "AutoSubs Caption",
    presetSettings = placed_global_preset,
    subtitleData = {
        transcriptId = "tx-e2e",
        language = "en",
        speakers = {
            {
                id = "0",
                name = "Host",
                color = "#FF0000",
                style = "Fill",
                styleOverrides = { OutlineEnabled = 1 },
            },
            {
                id = "1",
                name = "Guest",
                color = "#0000FF",
                style = "Fill",
            },
        },
        segments = {
            {
                start = 0,
                ["end"] = 1.5,
                text = "Hello world",
                secondaryText = "Hola mundo",
                speaker_id = "0",
                words = {
                    { word = "Hello", start = 0.0, ["end"] = 0.6 },
                    { word = " world", start = 0.6, ["end"] = 1.5 },
                },
                -- Segment macroSettings MUST override speaker color (#FF0000 -> yellow).
                macroSettings = {
                    FontSize = 0.12,
                    FillColorRed = 1,
                    FillColorGreen = 1,
                    FillColorBlue = 0,
                    BackgroundEnabled = 1,
                },
            },
            {
                start = 2.0,
                ["end"] = 3.5,
                text = "Welcome back",
                secondaryText = "こんにちは",
                speaker_id = "1",
                styleOverrides = { FontSize = 0.09, HighlightColorRed = 0.25 },
            },
            {
                start = 4.0,
                ["end"] = 5.5,
                text = "Line 1\nAlready paired",
                secondaryText = "Already paired", -- must NOT duplicate!
                speaker_id = "0",
                -- No per-segment overrides -> inherits global + speaker color + speaker.styleOverrides.
            },
            {
                start = 6.0,
                ["end"] = 7.0,
                text = "Plain cue",
                secondaryText = "   ", -- whitespace-only -> ignored!
                speaker_id = "1",
            },
        },
    },
}, function(r)
    check(r.result and r.result.ok == true, "AddSubtitles ok", tostring(r.result and r.result.detail))
    local items = current_tl:GetItemListInTrack("video", 1)
    check(#items == 4, "AddSubtitles placed 4 clips on V1", "got=" .. #items)

    -- Verify shared global presetSettings was never mutated.
    check(placed_global_preset.FontSize == 0.08 and placed_global_preset.BackgroundEnabled == nil,
        "AddSubtitles did not mutate global presetSettings")

    -- Clip 1: bilingual English + Spanish + segment macroSettings overriding speaker color.
    local c1 = items[1]:GetFusionCompByIndex(1)
    check(c1:FindTool("Template"):GetInput("Text") == "Hello world\nHola mundo",
        "Clip 1 bilingual secondaryText combined", tostring(c1:FindTool("Template"):GetInput("Text")))
    local t1 = c1:FindTool("AutoSubs")
    check(t1:GetInput("FontSize") == 0.12, "Clip 1 segment macroSettings FontSize=0.12")
    check(t1:GetInput("FillColorRed") == 1 and t1:GetInput("FillColorGreen") == 1 and t1:GetInput("FillColorBlue") == 0,
        "Clip 1 segment macroSettings overrides speaker Fill color")
    check(t1:GetInput("OutlineEnabled") == 1, "Clip 1 inherits speaker.styleOverrides")
    check(t1:GetInput("BackgroundEnabled") == 1, "Clip 1 gets segment BackgroundEnabled")

    -- Clip 2: bilingual English + Japanese UTF-8 + segment styleOverrides.
    local c2 = items[2]:GetFusionCompByIndex(1)
    check(c2:FindTool("Template"):GetInput("Text") == "Welcome back\nこんにちは",
        "Clip 2 UTF-8 Japanese secondaryText intact", tostring(c2:FindTool("Template"):GetInput("Text")))
    local t2 = c2:FindTool("AutoSubs")
    check(t2:GetInput("FontSize") == 0.09, "Clip 2 styleOverrides FontSize=0.09")
    check(t2:GetInput("HighlightColorRed") == 0.25, "Clip 2 styleOverrides HighlightColorRed=0.25")
    check(t2:GetInput("FillColorBlue") == 1 and t2:GetInput("FillColorRed") == 0, "Clip 2 keeps speaker 1 blue fill")

    -- Clip 3: no duplicate secondaryText, unpolluted by Clip 1/2 overrides.
    local c3 = items[3]:GetFusionCompByIndex(1)
    check(c3:FindTool("Template"):GetInput("Text") == "Line 1\nAlready paired",
        "Clip 3 does not duplicate secondaryText", tostring(c3:FindTool("Template"):GetInput("Text")))
    local t3 = c3:FindTool("AutoSubs")
    check(t3:GetInput("FontSize") == 0.08, "Clip 3 inherits global FontSize=0.08 (unpolluted)")
    check(t3:GetInput("BackgroundEnabled") == nil, "Clip 3 has no leaked BackgroundEnabled")
    check(t3:GetInput("FillColorRed") == 1 and t3:GetInput("FillColorGreen") == 0, "Clip 3 keeps speaker 0 red fill")
    check(t3:GetInput("OutlineEnabled") == 1, "Clip 3 keeps speaker 0 OutlineEnabled")

    -- Clip 4: whitespace-only secondaryText ignored.
    local c4 = items[4]:GetFusionCompByIndex(1)
    check(c4:FindTool("Template"):GetInput("Text") == "Plain cue",
        "Clip 4 ignores whitespace-only secondaryText")
end)

-- 4.5 BatchApplyStyle: mid-timeline cascade + targetSpeakerId filter
enqueue({
    func = "BatchApplyStyle",
    filePath = "/virtual/tx.json",
    targetSpeakerId = "0",
    presetSettings = {
        Font = "Arial Rounded MT Bold",
        FontSize = 0.07,
    },
    subtitleData = {
        transcriptId = "tx-e2e",
        language = "en",
        speakers = {
            { id = "0", name = "Host", color = "#00FF00", style = "Fill", styleOverrides = { OutlineEnabled = 0 } },
            { id = "1", name = "Guest", color = "#0000FF", style = "Fill" },
        },
        segments = {
            {
                start = 0, ["end"] = 1.5, text = "Hello world", speaker_id = "0",
                macroSettings = { FontSize = 0.14 },
            },
            { start = 2.0, ["end"] = 3.5, text = "Welcome back", speaker_id = "1" },
            { start = 4.0, ["end"] = 5.5, text = "Line 1\nAlready paired", speaker_id = "0" },
            { start = 6.0, ["end"] = 7.0, text = "Plain cue", speaker_id = "1" },
        },
    },
}, function(r)
    check(r.ok == true, "BatchApplyStyle ok", tostring(r.detail or r.error))
    check(r.matched == 2 and r.updated == 2, "BatchApplyStyle matched & updated 2 speaker-0 clips",
        "matched=" .. tostring(r.matched) .. " updated=" .. tostring(r.updated))
    local items = current_tl:GetItemListInTrack("video", 1)
    local t1 = items[1]:GetFusionCompByIndex(1):FindTool("AutoSubs")
    local t2 = items[2]:GetFusionCompByIndex(1):FindTool("AutoSubs")
    local t3 = items[3]:GetFusionCompByIndex(1):FindTool("AutoSubs")
    check(t1:GetInput("FontSize") == 0.14, "BatchApplyStyle keeps seg 1 macroSettings FontSize=0.14")
    check(t1:GetInput("OutlineEnabled") == 0, "BatchApplyStyle applies speaker.styleOverrides OutlineEnabled=0")
    check(t2:GetInput("FontSize") == 0.09, "BatchApplyStyle did not touch speaker 1 clip 2")
    check(t3:GetInput("FontSize") == 0.07 and t3:GetInput("FillColorGreen") == 1,
        "BatchApplyStyle updates speaker 0 clip 3 to global FontSize=0.07 + green fill")
end)

-- 4.6 AddSubtitles with third-party Text+ title (never runs macro helper scripts)
enqueue({
    func = "AddSubtitles",
    filePath = "/virtual/tx-3p.json",
    trackIndex = "0",
    templateName = "Third Party Title",
    subtitleData = {
        transcriptId = "tx-3p",
        segments = {
            { start = 0, ["end"] = 1, text = "Hello", secondaryText = "Bonjour" },
        },
    },
}, function(r)
    check(r.result and r.result.ok == true, "AddSubtitles Text+ fallback ok")
    local items = current_tl:GetItemListInTrack("video", 2)
    check(#items == 1, "Text+ clip placed on new track V2")
    local comp = items[1]:GetFusionCompByIndex(1)
    check(comp:FindTool("Template"):GetInput("StyledText") == "Hello\nBonjour",
        "Text+ receives bilingual StyledText")
    check(comp:FindTool("AutoSubs") == nil, "Text+ has no AutoSubs tool")
end)

-- 4.7 AddMarkers (silence & filler markers + malformed entries)
enqueue({
    func = "AddMarkers",
    markers = {
        { timeSec = 1.5, color = "Yellow", name = "Silence", note = "1.2s gap" },
        { timeSec = 3.25, color = "Red", name = "Filler", note = "um" },
        "not-a-table-ignored",
    },
}, function(r)
    check(r.ok == true and r.added == 2, "AddMarkers placed 2 markers, skipped malformed",
        "added=" .. tostring(r.added))
    check(current_tl.markers[1].frame == 45 and current_tl.markers[1].color == "Yellow",
        "Silence marker placed at frame 45 @ 30fps")
    check(current_tl.markers[2].frame == 98 and current_tl.markers[2].color == "Red",
        "Filler marker placed at frame 98 @ 30fps")
end, function()
    current_tl.frameRate = 30
    current_tl.markers = {}
end)

enqueue({ func = "AddMarkers", markers = {} }, function(r)
    check(r.ok == true and r.added == 0, "AddMarkers handles empty list")
end)

-- 4.8 OpenPresetEdit -> SavePresetEdit (with nil full-dict GetClipProperty!)
local saved_tc_before_edit = nil
local track_count_before_edit = nil
enqueue({
    func = "OpenPresetEdit",
    initialSettings = { FontSize = 0.11, FillColorRed = 0.5 },
}, function(r)
    check(r.ok == true, "OpenPresetEdit ok", tostring(r.error))
    check(current_tl:GetTrackCount("video") == track_count_before_edit + 1, "OpenPresetEdit added preview track")
    local pvTrack = current_tl:GetTrackCount("video")
    check(current_tl:GetTrackName("video", pvTrack) == "AutoSubs Preview", "Preview track named properly")
    local pvItem = current_tl:GetItemListInTrack("video", pvTrack)[1]
    check(pvItem ~= nil and pvItem:GetMarkerByCustomData("AutoSubsPresetEdit") ~= nil,
        "Preview clip stamped with AutoSubsPresetEdit marker")
    local tool = pvItem:GetFusionCompByIndex(1):FindTool("AutoSubs")
    check(tool:GetInput("FontSize") == 0.11 and tool:GetInput("FillColorRed") == 0.5,
        "OpenPresetEdit seeded initialSettings")
    -- Simulate user tweaking InputKeys inside Resolve Fusion Inspector.
    tool:SetInput("FontSize", 0.15)
    tool:SetInput("FillColorGreen", 0.2)
end, function()
    current_tl.frameRate = 24
    current_tl.currentTimecode = "00:00:02:10"
    saved_tc_before_edit = current_tl.currentTimecode
    track_count_before_edit = current_tl:GetTrackCount("video")
    current_mp.onlySingleKeyProps = true -- Regression test: GetClipProperty() returns nil!
end)

-- Stacking OpenPresetEdit MUST be rejected.
enqueue({ func = "OpenPresetEdit" }, function(r)
    check(type(r.error) == "string", "stacked OpenPresetEdit rejected")
end)

enqueue({ func = "SavePresetEdit", exportDir = "/virtual/previews" }, function(r)
    check(r.error == nil, "SavePresetEdit ok", tostring(r.error))
    check(r.settings and r.settings.FontSize == 0.15, "SavePresetEdit read tweaked FontSize=0.15")
    check(r.settings and r.settings.FillColorGreen == 0.2, "SavePresetEdit read tweaked FillColorGreen=0.2")
    check(type(r.previewPath) == "string" and r.previewPath:match("%.png$"),
        "SavePresetEdit generated still preview PNG", tostring(r.previewError or r.previewPath))
    check(#render_state.exportedStills == 1, "SavePresetEdit used ExportCurrentFrameAsStill")
    check(current_tl:GetTrackCount("video") == track_count_before_edit,
        "SavePresetEdit tore down temporary preview track")
    check(current_tl:GetCurrentTimecode() == saved_tc_before_edit,
        "SavePresetEdit restored original playhead timecode")
end)

-- SavePresetEdit with no active session MUST error cleanly.
enqueue({ func = "SavePresetEdit" }, function(r)
    check(type(r.error) == "string", "SavePresetEdit without session returns error")
end)

-- 4.9 OpenPresetEdit -> CancelPresetEdit
enqueue({ func = "OpenPresetEdit" }, function(r)
    check(r.ok == true, "second OpenPresetEdit ok")
end, function()
    current_tl.currentTimecode = "00:00:04:05"
    track_count_before_edit = current_tl:GetTrackCount("video")
    current_mp.onlySingleKeyProps = false
end)

enqueue({ func = "CancelPresetEdit" }, function(r)
    check(r.ok == true, "CancelPresetEdit ok")
    check(current_tl:GetTrackCount("video") == track_count_before_edit,
        "CancelPresetEdit tore down temporary track")
    check(current_tl:GetCurrentTimecode() == "00:00:04:05",
        "CancelPresetEdit restored playhead timecode")
end)

-- 4.10 Nil timeline safety check
enqueue({ func = "GetTimelineInfo" }, function(r)
    check(r.timelineId == "" and r.name == "No timeline selected",
        "GetTimelineInfo handles nil timeline safely")
end, function()
    current_tl = nil
end)

enqueue({ func = "AddMarkers", markers = { { timeSec = 1, color = "Yellow", name = "S", note = "" } } }, function(r)
    check(type(r.error) == "string", "AddMarkers handles nil timeline safely")
end)

-- 4.11 Large chunked request (> 32 KB table.concat path matching resolve_bridge.rs)
do
    local big_segs = {}
    for i = 1, 500 do
        big_segs[i] = { start = i, ["end"] = i + 0.5, text = string.rep("A", 80) }
    end
    enqueue({
        func = "CheckTrackConflicts",
        filePath = "/virtual/big.json",
        trackIndex = "1",
        subtitleData = { transcriptId = "big", segments = big_segs },
    }, function(r)
        check(r.hasConflicts == true, "Chunked >32KB request read cleanly through fu:OpenFile+ReadLine")
    end, function()
        current_tl = timelines[1]
    end)
end

-- 4.12 Clean shutdown via Exit
enqueue({ func = "Exit" }, function(r)
    check(r.message == "Server shutting down", "Exit shuts down server cleanly")
end)

-- Enter strict Resolve Free 21.1.2 sandbox: wipe prohibited globals.
local saved_globals = {
    io = io, ffi = rawget(_G, "ffi"), package = package, require = require,
    loadfile = loadfile, dofile = dofile,
}
local mock_os = {
    time = host_os.time,
    date = host_os.date,
    clock = host_os.clock,
    getenv = function(k)
        if k == "HOME" then return "/virtual/home" end
        return nil
    end,
}

_G.io = nil
_G.ffi = nil
_G.package = nil
_G.require = nil
_G.loadfile = nil
_G.dofile = nil
_G.os = mock_os
_G.resolve = mock_resolve
_G.fusion = mock_fusion
_G.bmd = {
    wait = function() feed_next_request() end,
    fileexists = function(path) return vfs[path] ~= nil end,
    direxists = function() return false end,
}

-- Seed first request before entering bootstrap -> Init -> StartServer.
feed_next_request()

-- Boot through the real bootstrap.lua bundled-module path (zero loadfile!).
local boot = assert(load(MODULE_SOURCES.bootstrap, "=bootstrap"))()
boot("/virtual/resources", "/usr/bin/dubs", false, {
    mode = "manual",
    mailbox_dir = MAILBOX_DIR,
    modules = MODULE_SOURCES,
})

-- Drain verification of the final Exit response.
feed_next_request()

check(active_req == nil and #queue == 0, "all queued mailbox requests completed",
    "remaining=" .. #queue .. (active_req and (" active=" .. active_req.payload.func) or ""))
check(ui_manager_touched == false, "fusion.UIManager was NEVER accessed")

-- Restore host globals for clean process exit and summary.
_G.io = saved_globals.io
_G.ffi = saved_globals.ffi
_G.package = saved_globals.package
_G.require = saved_globals.require
_G.loadfile = saved_globals.loadfile
_G.dofile = saved_globals.dofile
_G.os = host_os

-- ---------------------------------------------------------------------------
-- Suite 5: font_fallback.lua sanity check
-- ---------------------------------------------------------------------------
section("5. font_fallback.lua sanity check")
do
    local ff = _G.AutoSubs_require("font_fallback")
    local next_ja, swap_ja = ff.maybe_override({ Font = ff.DEFAULT_FONT, Style = "Regular" }, "ja")
    check(next_ja.Font == "Noto Sans JP" and swap_ja and not swap_ja.missing,
        "font_fallback swaps ja to Noto Sans JP", tostring(next_ja and next_ja.Font))
    local next_en, swap_en = ff.maybe_override({ Font = ff.DEFAULT_FONT, Style = "Regular" }, "en")
    check(next_en.Font == ff.DEFAULT_FONT and swap_en == nil,
        "font_fallback leaves Latin on default font")
    local next_sub, swap_sub = ff.maybe_override({ Font = "Futura", Style = "Bold" }, "en")
    check(next_sub.Font == "Segoe UI" and swap_sub and swap_sub.script == "font_substitute",
        "font_fallback substitutes missing Futura with Segoe UI", tostring(next_sub and next_sub.Font))
end

-- ---------------------------------------------------------------------------
-- Suite 6: v1.0.2 aspect-ratio, safe bounds & 10-minute frame-drift checks
-- ---------------------------------------------------------------------------
section("6. v1.0.2 aspect-ratio, safe bounds & frame-drift")
do
    -- Safe-width bounds & long-word wrapping in caption_style.lua.
    local cs = assert(load(MODULE_SOURCES.caption_style, "=caption_style"))()
    check(cs.max_layout_width("vertical_9_16") == 0.80, "vertical_9_16 max width is 0.80")
    check(cs.max_layout_width("square_1_1") == 0.80, "square_1_1 max width is 0.80")
    check(cs.max_layout_width("portrait_4_5") == 0.80, "portrait_4_5 max width is 0.80")
    check(cs.max_layout_width("landscape_16_9") == 0.84, "landscape_16_9 max width is 0.84")

    local clamped_v = cs.clamp_safe_bounds({ LayoutWidth = 0.95, HAnchor = 0.95 }, "vertical_9_16")
    check(clamped_v.LayoutWidth == 0.80, "vertical LayoutWidth clamped to 0.80")
    check(clamped_v.HAnchor == 0.80, "vertical HAnchor clamped to 0.80")
    check(clamped_v.WordWrap == 1, "vertical WordWrap forced to 1")

    local clamped_l = cs.clamp_safe_bounds({ LayoutWidth = 0.98, HAnchor = -0.95 }, "landscape_16_9")
    check(clamped_l.LayoutWidth == 0.84, "landscape LayoutWidth clamped to 0.84")
    check(clamped_l.HAnchor == -0.84, "landscape negative HAnchor clamped to -0.84")
    check(clamped_l.WordWrap == 1, "landscape WordWrap forced to 1")

    local wrapped = cs.wrap_long_words("supercalifragilisticexpialidocious ok", 12)
    check(wrapped:find("\n", 1, true) ~= nil, "wrap_long_words breaks overly long word")
    check(wrapped:find("ok", 1, true) ~= nil, "wrap_long_words preserves short words")

    -- 10-minute (600s) zero-drift frame-boundary snapping across all 6 rates.
    local tc = assert(load(MODULE_SOURCES.timecode, "=timecode"))()
    for _, fps in ipairs({ 23.976, 24, 25, 29.97, 30, 60 }) do
        local start_tc = "00:00:00:00"
        local max_err = 0
        local bad_order = 0
        for i = 0, 200 do
            local t0 = i * 3.0
            local t1 = t0 + 2.5
            local f0, f1 = tc.snap_cue(t0, t1, fps, start_tc)
            if f1 <= f0 then bad_order = bad_order + 1 end
            local err = math.abs(f0 - math.floor(t0 * fps + 0.5))
            if err > max_err then max_err = err end
        end
        check(bad_order == 0, "snap_cue monotonic @" .. tostring(fps), "bad=" .. bad_order)
        check(max_err == 0, "snap_cue zero 10-min drift @" .. tostring(fps), "max_err=" .. max_err)
    end

    -- Verify version.lua bumped to 1.0.2.
    local ver = assert(load(MODULE_SOURCES.version, "=version"))()
    check(ver == "1.0.2", "version.lua is 1.0.2", tostring(ver))
end

-- ---------------------------------------------------------------------------
-- Summary
-- ---------------------------------------------------------------------------
print(string.format("\n%d passed, %d failed", PASS, FAIL))
host_os.exit(FAIL == 0 and 0 or 1)
