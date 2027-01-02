local drawableSpriteStruct = require("structs.drawable_sprite")
local enums = require("consts.celeste_enums")
local utils = require("utils")

local spinnerConnectionDistanceSquared = 24 * 24
local dustEdgeColor = {1.0, 0.0, 0.0}

local defaultSpinnerColor = "blue"
local unknownSpinnerColor = "blue"
local spinnerColors = {
    "blue",
    "red",
    "purple",
    "core",
    "rainbow"
}
local colorOptions = {}

for _, color in ipairs(spinnerColors) do
    colorOptions[utils.titleCase(color)] = color
end

-- Doesn't have textures directly, handled by code
local customSpinnerColors = {
    core = "red",
    rainbow = "white"
}

local spinner = {}

spinner.name = "spinner"
spinner.fieldInformation = {
    color = {
        options = colorOptions,
        editable = false
    }
}
spinner.placements = {
    {
        name = "dust_sprite",
        data = {
            color = "blue",
            dust = true,
            attachToSolid = false
        }
    }
}

for _, color in ipairs(spinnerColors) do
    table.insert(spinner.placements, {
        name = color,
        data = {
            color = color,
            dust = false,
            attachToSolid = false
        }
    })
end

local function getSpinnerTexture(entity, color, foreground)
    local prefix = (foreground or foreground == nil) and "fg_" or "bg_"

    return "danger/crystal/" .. prefix .. color .. "00"
end

local function getSpinnerSprite(entity, foreground)
    -- Prevent color from spinner to tint the drawable sprite
    local color = string.lower(entity.color or defaultSpinnerColor)
    local position = {
        x = entity.x,
        y = entity.y
    }

    if customSpinnerColors[color] then
        color = customSpinnerColors[color]
    end

    local texture = getSpinnerTexture(entity, color, foreground)
    local sprite = drawableSpriteStruct.fromTexture(texture, position)

    -- Check if texture color exists, otherwise use default color
    -- Needed because Rainbow and Core colors doesn't have textures
    if sprite then
        return sprite

    else
        texture = getSpinnerTexture(entity, unknownSpinnerColor, foreground)

        return drawableSpriteStruct.fromTexture(texture, position)
    end
end

-- Summit: spinners of a room by cells as large as their reach, to only look at close ones.
local cellsOfRooms = setmetatable({}, {__mode = "k"})

local function getCells(room)
    if cellsOfRooms[room] then
        return cellsOfRooms[room]
    end

    local cells = {}

    for index, target in ipairs(room.entities) do
        if target._name == spinner.name and target.x and target.y then
            local key = math.floor(target.x / 24) .. "," .. math.floor(target.y / 24)

            cells[key] = cells[key] or {}
            table.insert(cells[key], {index = index, entity = target})
        end
    end

    cellsOfRooms[room] = cells

    return cells
end

-- Those before the entity in the room, all of them when it is not there.
local function getEarlierNeighbours(room, entity)
    local cells = getCells(room)
    local column, row = math.floor(entity.x / 24), math.floor(entity.y / 24)
    local found, own = {}, math.huge

    for x = column - 1, column + 1 do
        for y = row - 1, row + 1 do
            for _, spinner in ipairs(cells[x .. "," .. y] or {}) do
                found[#found + 1] = spinner

                if spinner.entity == entity then
                    own = spinner.index
                end
            end
        end
    end

    table.sort(found, function(a, b) return a.index < b.index end)

    local earlier = {}

    for _, spinner in ipairs(found) do
        if spinner.index < own then
            earlier[#earlier + 1] = spinner.entity
        end
    end

    return earlier
end

local function getConnectionSprites(room, entity)
    -- TODO - This can create some overlaps, can be improved later

    local sprites = {}

    for _, target in ipairs(getEarlierNeighbours(room, entity)) do
        if entity._name == target._name and not target.dust and entity.attachToSolid == target.attachToSolid then
            if utils.distanceSquared(entity.x, entity.y, target.x, target.y) < spinnerConnectionDistanceSquared then
                local connectorData = {
                    x = math.floor((entity.x + target.x) / 2),
                    y = math.floor((entity.y + target.y) / 2),
                    color = entity.color
                }
                local sprite = getSpinnerSprite(connectorData, false)

                sprite.depth = -8499

                table.insert(sprites, sprite)
            end
        end
    end

    return sprites
end

function spinner.depth(room, entity)
    return entity.dusty and -50 or -8500
end

function spinner.sprite(room, entity)
    local dusty = entity.dust

    if dusty then
        local position = {
            x = entity.x,
            y = entity.y
        }

        local baseTexture = "danger/dustcreature/base00"
        local baseOutlineTexture = "dust_creature_outlines/base00"
        local baseSprite = drawableSpriteStruct.fromTexture(baseTexture, position)
        local baseOutlineSprite = drawableSpriteStruct.fromInternalTexture(baseOutlineTexture, entity)

        baseOutlineSprite:setColor(dustEdgeColor)

        return {
            baseOutlineSprite,
            baseSprite
        }

    else
        local sprites = getConnectionSprites(room, entity)
        local mainSprite = getSpinnerSprite(entity)

        table.insert(sprites, mainSprite)

        return sprites
    end
end

function spinner.selection(room, entity)
    local dusty = entity.dust

    if dusty then
        local baseSprite = drawableSpriteStruct.fromTexture("danger/dustcreature/base00", entity)

        return baseSprite:getRectangle()

    else
        return utils.rectangle(entity.x - 8, entity.y - 8, 16, 16)
    end
end

return spinner