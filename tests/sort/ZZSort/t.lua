-- C_Container.SortBags over two fake bags (see tests/sort/run.sh).
local bag = { [0] = {}, [1] = {} }
local info = { [6948]={15,0,0,1,1,1,"Hearthstone"}, [100]={0,0,0,1,20,1,"Bread"}, [200]={4,1,7,1,1,2,"Pants"}, [300]={15,0,0,1,1,0,"Junk"}, [400]={4,2,1,1,1,3,"Helm"} }
bag[0] = { [1]={300,1}, [2]={100,5}, [3]={200,1}, [5]={100,7}, [6]={6948,1} }
bag[1] = { [1]={400,1}, [3]={100,20}, [4]={300,1} }
local cursor
GetContainerNumSlots = function(b) return bag[b] and 6 or 0 end
GetContainerItemLink = function(b,s) local it = bag[b] and bag[b][s]; return it and ("|Hitem:"..it[1]..":0:0:0|h[x]|h") end
GetContainerItemInfo = function(b,s) local it = bag[b] and bag[b][s]; if it then return "tex", it[2], false end end
GetItemInfo = function(id) return info[id] and info[id][7] end
__classicapi_item_class = function(id) local i=info[id]; if i then return i[1],i[2],i[3],i[4],i[5],i[6] end end
GetInventoryItemLink = function() return nil end
CursorHasItem = function() return cursor ~= nil end
PickupContainerItem = function(b,s)
  if not cursor then cursor = {b,s}; return end
  local fb, fs, n = cursor[1], cursor[2], cursor[3]; cursor = nil
  local a, d = bag[fb][fs], bag[b][s]
  if n and not d then bag[b][s] = {a[1], n}; a[2] = a[2]-n; return end
  if a and d and a[1]==d[1] and d[2] < info[d[1]][5] then
    local m = math.min(n or a[2], info[d[1]][5]-d[2]); d[2]=d[2]+m; a[2]=a[2]-m; if a[2]==0 then bag[fb][fs]=nil end; return
  end
  bag[b][s], bag[fb][fs] = a, d
end
SplitContainerItem = function(b,s,n) cursor = {b,s,n} end
function ZZDump() local out = {} for b=0,1 do for s=1,6 do local it=bag[b][s]; table.insert(out, it and (it[1]..'x'..it[2]) or '-') end end return table.concat(out,' ') end
