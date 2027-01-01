--[[
    Caption styling: everything that differs between the two kinds of caption.

    AutoSubs ships a Fusion macro that animates each word, and also supports any
    Text+ or Fusion title already in the user's media pool. Placing subtitles,
    restyling clips already on the timeline and rendering a preview thumbnail
    all have to handle both, and all three used to carry their own copy of the
    branch. They had already drifted: a missing SetInputValues helper was a hard
    error in one, a per-clip failure in another and a bare print in the third.

    This module owns that branch, so those three become one call each and share
    one error policy.
]]

local caption_style = {}

--- Name of the macro's root tool inside a caption comp.
local AUTOSUBS_TOOL = "AutoSubs"

--- What the bundled caption template is called in the media pool and in the UI.
--- The clip itself is versioned ("AutoSubs Caption 2026-01-01") so an upgrade
--- can sit alongside the old one, but everything outside this module deals in
--- the plain display name.
caption_style.DISPLAY_NAME = "AutoSubs Caption"
caption_style.BIN_NAME = "AutoSubs"

--- The versioned clip name for the template this build ships.
function caption_style.versioned_name(templateVersion)
    return caption_style.DISPLAY_NAME .. " " .. templateVersion
end

--- Whether a media pool clip name refers to the bundled caption template, in
--- any of its versions.
function caption_style.is_autosubs_template(templateName)
    if type(templateName) ~= "string" then return false end
    local display = caption_style.DISPLAY_NAME
    return templateName == display
        or templateName:sub(1, #display + 1) == display .. " "
end

--- TextPlus style slots, indexed as the tool names its inputs (Red1, Enabled2...).
local STYLE_INDEX = {
    Fill = 1,
    Outline = 2,
    Shadow = 3,
    Background = 4,
}

--- Channel names, matching both hex_to_rgb's keys and the TextPlus inputs.
local RGB_CHANNELS = { "Red", "Green", "Blue" }

--- UTF-8 aware character count, for word offsets into the caption text.
local function utf8len(s)
    local _, count = string.gsub(s, "[^\128-\191]", "")
    return count
end

--- Convert a hex colour to Resolve's 0-1 range. Returns nil if unparseable.
function caption_style.hex_to_rgb(hex)
    if type(hex) ~= "string" then return nil end
    local r, g, b = hex:match("^#?(%x%x)(%x%x)(%x%x)$")
    if not r then return nil end
    return {
        Red = tonumber(r, 16) / 255,
        Green = tonumber(g, 16) / 255,
        Blue = tonumber(b, 16) / 255,
    }
end

--- Which kind of caption a comp holds: "autosubs" for the bundled macro,
--- "textplus" for anything else.
---
--- The macro's read and write helpers are Lua source carried in the comp's own
--- tool data, so this cannot rest on the tool name alone: a third-party title
--- out of the user's media pool could call its root tool "AutoSubs" and have
--- that data compiled and run. Callers name the media pool template the clip
--- came from, and only the bundled caption reaches the helper path.
function caption_style.kind_of(comp, templateName)
    if not caption_style.is_autosubs_template(templateName) then
        return "textplus"
    end
    if comp and comp:FindTool(AUTOSUBS_TOOL) then
        return "autosubs"
    end
    return "textplus"
end

--- Per-word highlight timing, as frame offsets into the caption's own comp.
function caption_style.word_timing(words, frameRate, segmentStart)
    local result = {}
    local startIndex = 0

    for _, word in ipairs(words or {}) do
        local endIndex = startIndex + utf8len(word.word) - 1
        table.insert(result, {
            startIndex = startIndex,
            endIndex   = endIndex,
            startFrame = math.floor((word.start - segmentStart) * frameRate),
            endFrame   = math.floor((word["end"] - segmentStart) * frameRate),
        })
        startIndex = endIndex + 1
    end

    return result
end

local function compile_helper(source, label)
    local compiler = rawget(_G, "loadstring") or load
    if type(compiler) ~= "function" then
        error("Lua chunk compiler is unavailable for " .. label)
    end
    local chunk, err = compiler(source)
    if not chunk then
        error("Failed to compile " .. label .. ": " .. tostring(err))
    end
    return chunk
end

--- Read the macro's current input values through its own GetInputValues helper.
function caption_style.read(tool)
    local getter = tool and tool:GetData("GetInputValues")
    if not getter or getter == "" then
        error("Caption macro is missing its GetInputValues helper")
    end
    return compile_helper(getter, "GetInputValues")()(tool)
end

--- Write input values through the macro's own SetInputValues helper.
function caption_style.write(comp, tool, settings)
    if not settings or next(settings) == nil then return end
    local setter = tool and tool:GetData("SetInputValues")
    if not setter or setter == "" then
        error("Caption macro is missing its SetInputValues helper")
    end
    compile_helper(setter, "SetInputValues")()(comp, tool, settings)
end

--- Copy a preset and overlay one speaker's colour, so each caption can diverge
--- without mutating the shared preset table.
function caption_style.with_speaker(settings, speaker)
    local out = {}
    if type(settings) == "table" then
        for k, v in pairs(settings) do out[k] = v end
    end

    if not speaker or not speaker.color or not speaker.style or speaker.style == "None" then
        return out
    end

    local color = caption_style.hex_to_rgb(speaker.color)
    if not color then return out end

    out[speaker.style .. "Enabled"] = 1
    for _, channel in ipairs(RGB_CHANNELS) do
        out[speaker.style .. "Color" .. channel] = color[channel]
    end

    return out
end

--- Apply a speaker's colour to a stock TextPlus tool, which has no preset
--- mechanism of its own.
function caption_style.apply_speaker_to_textplus(tool, speaker)
    if not tool or not speaker then return false end
    if not speaker.color or speaker.color == "" then return false end
    if not speaker.style or speaker.style == "None" then return false end

    local styleId = STYLE_INDEX[speaker.style]
    if not styleId then return false end

    local color = caption_style.hex_to_rgb(speaker.color)
    if not color then return false end

    for _, channel in ipairs(RGB_CHANNELS) do
        if color[channel] ~= nil then
            tool:SetInput(channel .. styleId, color[channel])
        end
    end
    tool:SetInput("Enabled" .. styleId, 1)
    return true
end

--- Hard safe layout width bounds per project type so captions never clip.
function caption_style.max_layout_width(projectType)
    if projectType == "vertical_9_16" or projectType == "square_1_1" or projectType == "portrait_4_5" then
        return 0.80
    end
    return 0.84
end

--- Clamp LayoutWidth / HAnchor and force WordWrap inside a settings table.
function caption_style.clamp_safe_bounds(settings, projectType)
    local maxW = caption_style.max_layout_width(projectType)
    local out = {}
    if type(settings) == "table" then
        for k, v in pairs(settings) do out[k] = v end
    end
    if type(out.LayoutWidth) == "number" then
        if out.LayoutWidth > maxW then out.LayoutWidth = maxW end
    else
        out.LayoutWidth = maxW
    end
    if type(out.HAnchor) == "number" and math.abs(out.HAnchor) > maxW then
        out.HAnchor = out.HAnchor < 0 and -maxW or maxW
    end
    out.WordWrap = 1
    return out
end

--- Wrap any single word longer than maxChars so captions never overflow edges.
function caption_style.wrap_long_words(text, maxChars)
    if type(text) ~= "string" then return text end
    local limit = tonumber(maxChars) or 20
    if limit < 4 then limit = 4 end
    local lines = {}
    for line in (text .. "\n"):gmatch("([^\n]*)\n") do
        local words = {}
        for word in line:gmatch("%S+") do
            if utf8len(word) > limit then
                local chunks = {}
                local pos = 1
                while pos <= #word do
                    chunks[#chunks + 1] = word:sub(pos, pos + limit - 1)
                    pos = pos + limit
                end
                words[#words + 1] = table.concat(chunks, "\n")
            else
                words[#words + 1] = word
            end
        end
        lines[#lines + 1] = table.concat(words, " ")
    end
    return table.concat(lines, "\n")
end

--[[
    Put text and styling into a caption comp, whichever kind it is.

    opts:
      templateName - the media pool template this clip came from, which is what
                 decides whether the bundled macro's helpers may be run
      text     - the caption's text (optional; nil leaves the text alone)
      words    - transcript words, for the per-word highlight (autosubs only)
      start    - the segment's start in seconds, which word times are relative to
      settings - macro input values (autosubs only)
      speaker  - speaker whose colour to overlay (optional)
      projectType - optional aspect-ratio class for safe frame bounds

    Returns the tool that carries this caption's style, which is what callers
    tag so later batch operations can find it again.
]]
function caption_style.apply(comp, opts)
    local kind = caption_style.kind_of(comp, opts.templateName)
    local maxW = caption_style.max_layout_width(opts.projectType)
    local text = opts.text
    if text ~= nil and opts.projectType ~= nil then
        local maxChars = (maxW <= 0.80) and 18 or 28
        text = caption_style.wrap_long_words(text, maxChars)
    end

    if kind == "textplus" then
        local tool = comp:FindTool("Template") or comp:FindToolByID("TextPlus")
        if not tool then
            error("Caption clip has no Text+ tool")
        end
        if text ~= nil then
            tool:SetInput("StyledText", text)
        end
        if opts.projectType ~= nil then
            tool:SetInput("LayoutWidth", maxW)
            tool:SetInput("WordWrap", 1)
        end
        caption_style.apply_speaker_to_textplus(tool, opts.speaker)
        return tool, kind
    end

    local tool = comp:FindTool(AUTOSUBS_TOOL)
    local template = comp:FindTool("Template") or comp:FindToolByID("TextPlus")

    if text ~= nil then
        if not template then
            error("AutoSubs caption is missing its text tool")
        end
        local frameRate = tonumber(comp:GetPrefs("Comp.FrameFormat.Rate")) or 24
        -- WordTiming is turned into keyframes by the macro's ExecuteOnChange
        -- when Text is set, so it has to be in place first.
        tool:SetData(
            "WordTiming",
            caption_style.word_timing(opts.words, frameRate, opts.start or 0)
        )
        template:SetInput("Text", text)

        -- Sync CharacterLevelStyling1.Text so the Follower1 -> CLS binding
        -- chain re-evaluates on playback. The macro's own callback does this
        -- too, but Fusion sometimes skips it.
        local cls = comp:FindTool("CharacterLevelStyling1")
        if cls then
            pcall(cls.SetInput, cls, "Text", text)
        end
    end

    local settings = opts.settings
    if opts.speaker then
        settings = caption_style.with_speaker(settings, opts.speaker)
    end
    if opts.projectType ~= nil then
        settings = caption_style.clamp_safe_bounds(settings, opts.projectType)
    end
    caption_style.write(comp, tool, settings)

    return tool, kind
end

return caption_style
