local host = {}

-- Small standard library additions that Lönn plugins take for granted.

unpack = unpack or table.unpack
table.unpack = table.unpack or unpack

local listMt = {}
listMt.__index = listMt
listMt.__call = function(self) return self end

local function list(t)
    return setmetatable(t, listMt)
end

function listMt:drop(n)
    return list({select(n + 1, unpack(self))})
end

listMt.concat = table.concat
listMt.insert = table.insert

function listMt:find(predicate)
    for _, v in ipairs(self) do
        if predicate(v) then
            return v
        end
    end
end

function string.split(s, separator)
    local parts, start = {}, 1

    if type(separator) == "number" or not separator or separator == "" then
        local size = tonumber(separator) or 1

        for i = 1, #s, size do
            parts[#parts + 1] = s:sub(i, i + size - 1)
        end

        return list(parts)
    end

    while true do
        local from, to = s:find(separator, start, true)

        if not from then
            break
        end

        parts[#parts + 1] = s:sub(start, from - 1)
        start = to + 1
    end

    parts[#parts + 1] = s:sub(start)

    return list(parts)
end

function string.contains(s, part)
    return s:find(part, 1, true) ~= nil
end

function table.shallowcopy(t)
    local copy = {}

    for k, v in pairs(t) do
        copy[k] = v
    end

    return setmetatable(copy, getmetatable(t))
end

function table.flip(t)
    local flipped = {}

    for k, v in pairs(t) do
        flipped[v] = k
    end

    return flipped
end

function table.keys(t)
    local keys = {}

    for k in pairs(t) do
        keys[#keys + 1] = k
    end

    return keys
end

function table.flatten(t)
    local flat = {}

    for _, v in ipairs(t) do
        if type(v) == "table" then
            for _, inner in ipairs(table.flatten(v)) do
                flat[#flat + 1] = inner
            end
        else
            flat[#flat + 1] = v
        end
    end

    return flat
end

function math.sign(n)
    return n > 0 and 1 or n < 0 and -1 or 0
end

function __iter(t)
    return pairs(t)
end

-- Modules of the original editor that make no sense here answer with nothing.

local function stub(name)
    return setmetatable({}, {
        __index = function(t, key)
            local value = stub(tostring(key))
            rawset(t, key, value)

            return value
        end,
        __call = function() end
    })
end

local function preload(name, module)
    package.preload[name] = function()
        return module
    end
end

for _, name in ipairs({
    "celeste_render", "viewport_handler", "scene_handler", "persistence", "history", "tool_utils",
    "tools.brush", "placement_utils", "input_device", "sprite_loader", "utils.threads", "nfd",
    "debug_utils", "window_utils", "selection_utils", "map_item_utils", "selection_item_utils",
    "layer_handlers", "snapshot_utils", "structs.smart_drawing_batch", "structs.snapshot",
    "updater", "backups", "lib.luajit-request.luajit-request", "room_hotkey_utils", "hotkey_handler",
    "utils.sandbox", "utils.serialize", "utils.keyboard", "utils.cursor", "scenes", "window_title"
}) do
    preload(name, stub(name))
end

rawset(package.preload["tool_utils"](), "getPersistenceMaterial", function() end)
rawset(package.preload["viewport_handler"](), "getRoomCoordinates", function(room)
    return (room.width or 320) / 2, (room.height or 184) / 2
end)

preload("ffi", {os = __platform, cdef = function() end})
preload("meta", {version = {1, 0, 13}})
preload("utils.os", {getOS = function() return __platform end})
preload("utils.tasks", {yield = function() end, update = function() end})
local function codepoint(char)
    local first = char:byte()

    if first < 128 then
        return first
    end

    local code = first % (first >= 240 and 8 or first >= 224 and 16 or 32)

    for i = 2, #char do
        code = code * 64 + char:byte(i) % 64
    end

    return code
end

preload("utf8", {
    codes = function(s)
        local position, size = 1, #s

        return function()
            if position > size then
                return nil
            end

            local start = position
            local char = s:match("^[%z\1-\127\194-\244][\128-\191]*", position) or s:sub(position, position)

            position = position + #char

            return start, codepoint(char)
        end
    end,
    codepoint = function(s) return codepoint(s) end,
    len = function(s)
        local _, count = s:gsub("[^\128-\191]", "")

        return count
    end,
    char = function(code) return __utf8(code) end,
    charpattern = "[%z\1-\127\194-\244][\128-\191]*"
})
preload("logging", {
    info = function() end,
    debug = function() end,
    warning = function(message) __warn(tostring(message)) end,
    error = function(message) __warn(tostring(message)) end
})
preload("configs", {
    debug = {logPluginLoading = false},
    editor = {
        triggersTrimModName = true,
        triggersUseCategoryColors = true,
        warnOnMissingTexture = false,
        warnOnMissingEntityHandler = false
    },
    graphics = {},
    general = {},
    hotkeys = {},
    ui = {}
})
preload("utils.config", {readConfig = function() return {} end, writeConfig = function() end})
preload("file_locations", {
    loennSimpleFolderName = "Loenn",
    getCelesteDir = function() return "" end,
    getPluginsPath = function() return "" end
})
preload("modification_warner", stub("modification_warner"))
preload("sub_layers", {
    getLayerVisible = function() return true end,
    parseLayerName = function(name) return name, -1 end,
    formatLayerName = function(name) return name end
})

local loadedState = {
    map = {rooms = {}},
    getLayerVisible = function() return true end,
    getSelectedRoom = function() return host.currentRoom end,
    getSelectedItem = function() return host.currentRoom end
}
preload("loaded_state", loadedState)

-- Windows and widgets of the original editor are never shown.
table.insert(package.loaders, function(name)
    if name:match("^ui[./]") or name == "ui" or name:match("^utils%.system") then
        return function() return stub(name) end
    end
end)

-- Paths and files

local filesystem = {}

function filesystem.filename(path)
    return path and path:match("[^/\\]*$")
end

function filesystem.dirname(path)
    return path and path:match("^(.*)[/\\]")
end

function filesystem.joinpath(...)
    local parts = type(...) == "table" and ... or {...}

    return table.concat(parts, "/")
end

function filesystem.splitpath(path)
    return path and path:split("/")()
end

function filesystem.convertToUnixPath(path)
    return path and (path:gsub("\\", "/"))
end

function filesystem.samePath(a, b)
    return a == b
end

function filesystem.fileExtension(path)
    return path and path:match("[^./\\]%.([^./\\]*)$")
end

function filesystem.stripExtension(path)
    return path and (path:gsub("%.[^./\\]*$", ""))
end

function filesystem.isFile(path)
    return __vfs_kind(path) == "file"
end

function filesystem.isDirectory(path)
    return __vfs_kind(path) == "directory"
end

function filesystem.pathAttributes(path)
    return {mode = __vfs_kind(path)}
end

function filesystem.listDir(path)
    return ipairs(__vfs_list(path, false))
end

function filesystem.getFilenames(path, recursive, filenames, predicate)
    filenames = filenames or {}

    for _, filename in ipairs(__vfs_list(path, recursive)) do
        if not predicate or predicate(filename) then
            filenames[#filenames + 1] = filename
        end
    end

    return filenames
end

function filesystem.mkpath() end

preload("utils.filesystem", filesystem)
preload("structs.apply", {decode = function(data) return data end, encode = function(data) return data end})

-- Drawing calls are recorded instead of drawn.

local numbers, strings, blocks
local color = {1, 1, 1, 1}
local lineWidth = 1
local currentItem, currentDepth = 0, 0
local WHITE = 0

local KIND = {quad = 1, line = 2, text = 3, tiles = 4, circle = 5}

local function record(kind, ...)
    local n = #numbers
    local r, g, b, a = color[1] or 1, color[2] or 1, color[3] or 1, color[4] or 1

    numbers[n + 1] = kind
    numbers[n + 2] = currentItem
    numbers[n + 3] = currentDepth
    numbers[n + 4], numbers[n + 5], numbers[n + 6], numbers[n + 7] = r, g, b, a

    for i = 1, 12 do
        numbers[n + 7 + i] = tonumber((select(i, ...))) or 0
    end
end

local graphics = {}

function graphics.setColor(r, g, b, a)
    if type(r) == "table" then
        color = {r[1], r[2], r[3], r[4] or 1}
    else
        color = {r, g, b, a or 1}
    end
end

function graphics.getColor()
    return color[1], color[2], color[3], color[4] or 1
end

function graphics.setLineWidth(width) lineWidth = width end
function graphics.getLineWidth() return lineWidth end

function graphics.newQuad(x, y, width, height)
    return {x = x, y = y, width = width, height = height, getViewport = function(self)
        return self.x, self.y, self.width, self.height
    end}
end

function graphics.draw(image, quad, x, y, rotation, scaleX, scaleY, offsetX, offsetY)
    if type(image) ~= "table" or not image.spriteId then
        return
    end

    quad = quad or image.quad
    record(KIND.quad, image.spriteId, quad.x, quad.y, quad.width, quad.height,
        x, y, rotation or 0, scaleX or 1, scaleY or scaleX or 1, offsetX or 0, offsetY or 0)
end

function graphics.drawLayer(image, layer, ...)
    graphics.draw(image, ...)
end

function graphics.line(...)
    local points = type(...) == "table" and ... or {...}

    for i = 1, #points - 3, 2 do
        record(KIND.line, points[i], points[i + 1], points[i + 2], points[i + 3], lineWidth)
    end
end

function graphics.polygon(mode, ...)
    local points = type(...) == "table" and ... or {...}
    local closed = {unpack(points)}

    closed[#closed + 1], closed[#closed + 2] = points[1], points[2]
    graphics.line(closed)
end

function graphics.rectangle(mode, x, y, width, height)
    if mode == "fill" then
        record(KIND.quad, WHITE, 0, 0, 1, 1, x, y, 0, width, height, 0, 0)
    else
        graphics.line(x, y, x + width, y, x + width, y + height, x, y + height, x, y)
    end
end

function graphics.circle(mode, x, y, radius)
    record(KIND.circle, x, y, radius, mode == "fill" and 1 or 0, lineWidth)
end

function graphics.ellipse(mode, x, y, radiusX)
    graphics.circle(mode, x, y, radiusX)
end

function graphics.print(text, x, y)
    strings[#strings + 1] = tostring(text)
    record(KIND.text, #strings, x, y)
end

function graphics.printf(text, x, y)
    graphics.print(text, x, y)
end

local font = {
    getWidth = function(_, text) return #tostring(text) * 6 end,
    getHeight = function() return 8 end,
    getLineHeight = function() return 1 end,
    getBaseline = function() return 6 end,
    getWrap = function(_, text) return #tostring(text) * 6, {tostring(text)} end
}

function graphics.getFont() return font end

love = {
    graphics = setmetatable(graphics, {__index = function() return function() end end}),
    filesystem = {
        getInfo = function(path)
            local kind = __vfs_kind(path)

            return kind and {type = kind}
        end,
        read = function(path) return __vfs_read(path) end,
        getDirectoryItems = function(path)
            local names = {}

            for _, filename in ipairs(__vfs_list(path, false)) do
                names[#names + 1] = filesystem.filename(filename)
            end

            return names
        end,
        newFile = function(path)
            local content = __vfs_read(path)

            return content and {read = function() return content end, close = function() end}
        end,
        getRealDirectory = function() end
    },
    timer = {getTime = function() return 0 end, getDelta = function() return 0 end},
    math = {
        random = math.random,
        setRandomSeed = math.randomseed,
        newRandomGenerator = function()
            return {
                random = function(_, ...) return math.random(...) end,
                setSeed = function(_, seed) math.randomseed(seed) end
            }
        end
    },
    keyboard = {isDown = function() return false end},
    mouse = {getPosition = function() return 0, 0 end}
}
io = {open = function() end}

-- Atlases

local atlases, sprites = {}, {}

local function spriteMeta(texture)
    if sprites[texture] ~= nil then
        return sprites[texture]
    end

    local id, width, height, offsetX, offsetY, realWidth, realHeight = __sprite(texture)
    local meta = false

    if id then
        local quad = graphics.newQuad(0, 0, width, height)
        local image = {
            spriteId = id,
            quad = quad,
            getDimensions = function() return width, height end,
            getWidth = function() return width end,
            getHeight = function() return height end
        }

        meta = {
            image = image, quad = quad, x = 0, y = 0, width = width, height = height,
            offsetX = offsetX, offsetY = offsetY, realWidth = realWidth, realHeight = realHeight,
            filename = texture, spriteId = id, loadedAt = 0
        }
    end

    sprites[texture] = meta

    return meta
end

function atlases.getResource(texture)
    return type(texture) == "string" and spriteMeta(texture) or nil
end

function atlases.addInternalPrefix(resource)
    return "@Internal@/" .. resource
end

function atlases.getInternalResource(resource)
    return atlases.getResource(resource)
end

local gameplay = setmetatable({}, {__index = function(_, texture) return atlases.getResource(texture) end})
atlases.Gameplay, atlases.gameplay = gameplay, gameplay
preload("atlases", atlases)

preload("autotiler", stub("autotiler"))
preload("brushes", setmetatable({
    getMaterialLookup = function(layer) return __tileset_names(layer) end,
    getValidTiles = function(layer) return __tileset_names(layer) end
}, {__index = function() return function() end end}))

-- Display names

local missingText = setmetatable({_exists = false}, {__tostring = function() return "" end})
getmetatable(missingText).__index = function() return missingText end

local textMt = {
    __tostring = function(self) return self._value or "" end,
    __index = function() return missingText end
}

local language = setmetatable({_exists = true}, textMt)

local function loadLanguage(path)
    for line in (__vfs_read(path) or ""):gmatch("[^\r\n]+") do
        local key, value = line:match("^%s*([^#=][^=]*)=%s*(.-)%s*$")

        if key and value ~= "" then
            local target = language

            for part in key:gmatch("[^.]+") do
                local child = rawget(target, part)

                if not child then
                    child = setmetatable({_exists = true}, textMt)
                    rawset(target, part, child)
                end

                target = child
            end

            rawset(target, "_value", (value:gsub("\\n", "\n")))
        end
    end
end

preload("utils.lang", {})

local entities, triggers, effects, modHandler, roomStruct, entityStruct, utils
local drawableFakeTiles = {}

-- Blocks of tiles are tiled on the Rust side, which knows the tilesets.
local function recordFakeTiles(room, x, y, tiles, layer, offsetX, offsetY, tint)
    local matrix = tiles.matrix
    local width, height = matrix:size()

    return {setmetatable({
        _type = "fakeTiles", matrix = matrix, width = width, height = height,
        layer = layer, x = offsetX or 0, y = offsetY or 0, tint = tint
    }, {__index = {
        getRectangle = function(self)
            return utils.rectangle(self.x, self.y, (self.width - 4) * 8, (self.height - 4) * 8)
        end
    }})}
end

local TILES_KEPT = 32

-- Moving an object leaves the tiles of a room alone, and they take long to read.
local function rememberTiles(struct)
    local decode, resize = struct.decode, struct.resize
    local known, count = {}, 0

    struct.decode = function(data)
        local text = type(data) == "table" and data.innerText or ""

        if not known[text] then
            if count == TILES_KEPT then
                known, count = {}, 0
            end

            known[text] = {tiles = decode(data), sizes = {}}
            count = count + 1
        end

        return known[text]
    end

    struct.resize = function(entry, width, height, default)
        if not entry.sizes then
            return resize(entry, width, height, default)
        end

        local size = width .. "x" .. height
        entry.sizes[size] = entry.sizes[size] or resize(entry.tiles, width, height, default)

        return entry.sizes[size]
    end
end

function host.load(mods)
    modHandler = require("mods")
    modHandler.mountMod = function() return false end
    utils = require("utils")

    local splitUnicode = utils.splitUTF8

    function utils.splitUTF8(s, separator)
        if (separator or 1) ~= 1 or s:find("[\128-\255]") then
            return splitUnicode(s, separator)
        end

        local characters = {}

        for i = 1, #s do
            characters[i] = s:sub(i, i)
        end

        return characters
    end

    for _, mod in ipairs(mods) do
        local mount = string.format(modHandler.specificModContent, mod.folder)
        local metadata = modHandler.readModMetadata(mod.path, mount, mod.folder)

        modHandler.loadedMods[mod.folder] = {metadata = metadata}
        modHandler.modMetadata[mod.folder] = metadata
    end

    local registry = {
        getLanguage = function() return language end,
        language = language,
        currentLanguageName = "en_gb"
    }
    package.loaded["language_registry"] = registry

    require("helpers.fake_tiles").generateFakeTilesSprites = recordFakeTiles

    entities, triggers, effects = require("entities"), require("triggers"), require("effects")
    roomStruct, entityStruct = require("structs.room"), require("structs.entity")

    rememberTiles(require("structs.tiles"))
    rememberTiles(require("structs.object_tiles"))

    entities.initDefaultRegistry()
    triggers.initDefaultRegistry()
    effects.initDefaultRegistry()

    entities.loadInternalEntities()
    triggers.loadInternalTriggers()
    effects.loadInternalEffects()
    entities.loadExternalEntities()
    triggers.loadExternalTriggers()
    effects.loadExternalEffects()

    loadLanguage("lang/en_gb.lang")

    for _, path in ipairs(modHandler.findLanguageFiles("lang")) do
        if filesystem.filename(path) == "en_gb.lang" then
            loadLanguage(path)
        end
    end
end

local KINDS = {
    entities = function() return entities, entities.registeredEntities end,
    triggers = function() return triggers, triggers.registeredTriggers end
}

function host.decodeRoom(level)
    return roomStruct.decode(level)
end

local function flatten(drawable, depth)
    if type(drawable) ~= "table" then
        return
    end

    local kind = utils.typeof(drawable)
    currentDepth = drawable.depth or depth or 0

    if kind == "fakeTiles" then
        color = drawable.tint or {1, 1, 1, 1}
        blocks[#blocks + 1] = drawable.matrix
        record(KIND.tiles, #blocks, drawable.x, drawable.y, drawable.width, drawable.height,
            drawable.layer == "tilesBg" and 1 or 0)
    elseif kind == "drawableSprite" or kind == "drawableFunction" or kind == "drawableText" then
        color = type(drawable.color) == "table" and drawable.color or {1, 1, 1, 1}
        lineWidth = 1
        drawable:draw()
    elseif drawable.getDrawableSprite then
        flatten(drawable:getDrawableSprite(), currentDepth)
    else
        local inherited = currentDepth

        for _, child in ipairs(drawable) do
            flatten(child, inherited)
        end
    end
end

local function begin()
    numbers, strings, blocks = {}, {}, {}
end

local function finish()
    local grids = {}

    for i, matrix in ipairs(blocks) do
        local cells = {}

        for j = 1, matrix._width * matrix._height do
            cells[j] = tostring(matrix[j])
        end

        grids[i] = table.concat(cells, "\1")
    end

    return numbers, strings, grids
end

-- Milliseconds an object can take before its plugin is stopped.
local ITEM_BUDGET = 200

local function drawItem(room, item, index)
    currentItem = index
    __budget(ITEM_BUDGET)

    local first = #numbers
    local ok, message = pcall(function()
        local drawable, depth = entities.getDrawable(item._name, nil, room, item)
        flatten(drawable, depth)
    end)

    if not ok then
        __warn(string.format("%s: %s", item._name, message))

        for i = #numbers, first + 1, -1 do
            numbers[i] = nil
        end
    end
end

-- Draws the objects from the first to the last one asked for.
function host.draw(room, first, last)
    host.currentRoom = room
    loadedState.map.rooms = {room}
    begin()

    for i = first, math.min(last, #room.entities) do
        drawItem(room, room.entities[i], i)
    end

    return finish()
end

function host.drawOne(room, item)
    host.currentRoom = room
    begin()
    drawItem(room, item, 1)

    return finish()
end

-- x, y, width, height for the item, then for each of its nodes.
function host.selection(room, kind, item)
    local module = KINDS[kind]()
    local flat = {}

    local function add(rectangle, fallback)
        local r = rectangle or fallback
        flat[#flat + 1] = r.x or fallback.x
        flat[#flat + 1] = r.y or fallback.y
        flat[#flat + 1] = r.width or 8
        flat[#flat + 1] = r.height or 8
    end

    __budget(ITEM_BUDGET)

    local ok, main, nodes = pcall(module.getSelection, room, item)

    add(ok and main or nil, item)

    for i, node in ipairs(item.nodes or {}) do
        add(ok and nodes and nodes[i] or nil, {x = (node.x or 0) - 2, y = (node.y or 0) - 2, width = 4, height = 4})
    end

    return flat
end

-- For every item of the kind: how many rectangles follow, then the rectangles.
function host.selections(room, kind)
    local flat = {}

    for _, item in ipairs(room[kind]) do
        local rectangles = host.selection(room, kind, item)
        flat[#flat + 1] = #rectangles / 4

        for _, number in ipairs(rectangles) do
            flat[#flat + 1] = number
        end
    end

    return flat
end

function host.triggers(room)
    local texts, colors = {}, {}

    for i, item in ipairs(room.triggers) do
        __budget(ITEM_BUDGET)

        local ok, text, fill = pcall(host.trigger, room, item)

        texts[i] = ok and text or item._name

        for channel = 1, 3 do
            colors[#colors + 1] = ok and fill and fill[channel] or 0.5
        end
    end

    return texts, colors
end

function host.trigger(room, item)
    local fill, border = triggers.triggerColor(room, item)

    return tostring(triggers.triggerText(room, item)), fill, border
end

function host.decodeItem(data)
    return entityStruct.decode(data)
end

function host.encodeItem(item)
    return entityStruct.encode(item)
end

local function plain(value, depth)
    if type(value) ~= "table" then
        local kept = type(value) == "string" or type(value) == "number" or type(value) == "boolean"

        if kept then
            return value
        end

        return nil
    end

    if (depth or 0) > 4 then
        return nil
    end

    local copy = {}

    for k, v in pairs(value) do
        if type(k) == "string" or type(k) == "number" then
            copy[k] = plain(v, (depth or 0) + 1)
        end
    end

    return copy
end

function host.placements(kind)
    local module = KINDS[kind]()
    local result = {}

    for _, placement in ipairs(module.getPlacements(kind)) do
        local item = placement.itemTemplate

        result[#result + 1] = {
            id = placement.name,
            name = tostring(placement.displayNameNoMods or placement.displayName),
            description = tostring(placement.tooltipText or ""),
            mods = plain(placement.associatedMods or {}),
            shape = placement.placementType or "point",
            item = plain(entityStruct.encode(item)),
            nodeCount = host.nodeLimits(kind, item)
        }
    end

    return result
end

function host.nodeLimits(kind, item)
    local ok, low, high = pcall(KINDS[kind]().nodeLimits, nil, kind, item)

    return ok and tonumber(low) or 0, ok and tonumber(high) or 0
end

local function options(info)
    local raw = utils.callIfFunction(info.options)
    local result = {}

    if type(raw) ~= "table" then
        return nil
    end

    local isList = #raw > 0

    for k, v in pairs(raw) do
        local label, value = k, v

        if isList and type(v) == "table" then
            label, value = v[1], v[2]
        elseif isList then
            label = v
        end

        if type(value) ~= "table" and value ~= nil then
            result[#result + 1] = {label = tostring(label), value = value}
        end
    end

    if not isList then
        table.sort(result, function(a, b) return a.label < b.label end)
    end

    return result
end

function host.fields(kind, item)
    local module = KINDS[kind]()
    local _, information = pcall(module.fieldInformation, kind, item)
    local _, order = pcall(module.fieldOrder, kind, item)
    local _, ignored = pcall(module.ignoredFields, kind, item)
    local names, defaults = module.languageData(language, kind, item)

    return host.describeFields(item, information, order, ignored, names, defaults)
end

function host.describeFields(item, information, order, ignored, names, defaults)
    information = type(information) == "table" and information or {}
    ignored = type(ignored) == "table" and table.flip(ignored) or {}

    local result, seen = {}, {}

    local function add(key)
        if seen[key] or ignored[key] or item[key] == nil or type(item[key]) == "table" or key:sub(1, 1) == "_" then
            return
        end

        seen[key] = true

        local info = information[key] or {}
        local label, help = names.attributes.name[key], names.attributes.description[key]

        if not label._exists then label = defaults.attributes.name[key] end
        if not help._exists then help = defaults.attributes.description[key] end

        result[#result + 1] = {
            key = key,
            label = label._exists and tostring(label) or utils.humanizeVariableName(key),
            help = help._exists and tostring(help) or "",
            type = tostring(info.fieldType or ""),
            minimum = tonumber(info.minimumValue),
            maximum = tonumber(info.maximumValue),
            editable = info.editable ~= false,
            options = info.options and options(info) or nil
        }
    end

    for _, key in ipairs(type(order) == "table" and order or {}) do
        add(key)
    end

    local rest = {}

    for key in pairs(item) do
        if type(key) == "string" then
            rest[#rest + 1] = key
        end
    end

    table.sort(rest)

    for _, key in ipairs(rest) do
        add(key)
    end

    return result
end

-- Edits go through the plugins, which know about sizes, walls and linked names.
function host.edit(room, kind, item, node, action, a, b, c, d)
    local module = KINDS[kind]()
    local selection = {item = item, node = node, layer = kind}
    local rectangle = utils.rectangle(item.x, item.y, item.width or 0, item.height or 0)

    for k, v in pairs({x = rectangle.x, y = rectangle.y, width = rectangle.width, height = rectangle.height}) do
        selection[k] = v
    end

    local method = module[action .. "Selection"]
    local changed = method and method(room, kind, selection, a, b, c, d)

    return changed and true or false, item
end

function host.resizable(kind, item)
    local module = KINDS[kind]()
    local ok, horizontal, vertical = pcall(module.canResize, nil, kind, item)

    return ok and horizontal and true or false, ok and vertical and true or false
end

function host.minimumSize(kind, item)
    local ok, width, height = pcall(KINDS[kind]().minimumSize, nil, kind, item)

    return ok and tonumber(width) or 8, ok and tonumber(height) or 8
end

function host.effects()
    local result = {}

    for name in pairs(effects.registeredEffects) do
        local style = {_name = name}
        local data = plain(effects.defaultData(style))

        result[#result + 1] = {
            id = name,
            name = effects.displayName(language, style),
            data = data,
            foreground = effects.canForeground(style),
            background = effects.canBackground(style),
            mods = plain(effects.associatedMods(style) or {})
        }
    end

    table.sort(result, function(x, y) return x.name < y.name end)

    return result
end

function host.effectFields(style)
    local names, defaults = effects.languageData(language, style)
    local information, order, ignored = effects.fieldInformation(style), effects.fieldOrder(style), effects.ignoredFields(style)

    return host.describeFields(style, information, order, ignored, names, defaults)
end

function host.known(kind)
    local _, registry = KINDS[kind]()
    local result = {}

    for name, handler in pairs(registry) do
        local mods = handler._loadedFromModName

        if handler.associatedMods and type(handler.associatedMods) == "table" then
            mods = handler.associatedMods
        end

        result[#result + 1] = {name = name, mods = plain(mods or {})}
    end

    return result
end

function host.counts()
    local function count(t)
        local n = 0

        for _ in pairs(t) do n = n + 1 end

        return n
    end

    return count(entities.registeredEntities), count(triggers.registeredTriggers), count(effects.registeredEffects)
end

return host
