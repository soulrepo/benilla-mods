-- DataStore.pairs(t): every id and record of a store, in id order; any other table as pairs has it.
local pairs, ids = pairs, DataStore.ids
function DataStore.pairs(t)
  local list = ids(t)
  if not list then return pairs(t) end
  local i = 0
  return function()
    while true do
      i = i + 1
      local id = list[i]
      if id == nil then return nil end
      local record = t[id]
      if record ~= nil then return id, record end
    end
  end
end
