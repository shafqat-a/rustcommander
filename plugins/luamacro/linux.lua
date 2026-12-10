-- LuaFar's Linux services. Registration, key matching, scheduling, and
-- coroutine playback are implemented by the shipped upstream LuaMacro scripts.
local function join(...)
  return (table.concat({...}, "/"):gsub("/+", "/"))
end
local profile = os.getenv("XDG_CONFIG_HOME")
if not profile or profile:sub(1,1) ~= "/" then profile = join(os.getenv("HOME") or ".", ".config") end
profile = join(profile, "rustcommander")
win = {
  JoinPath = join,
  GetEnv = function(name)
    if name == "FARPROFILE" or name == "FARLOCALPROFILE" then return profile end
    return os.getenv(name)
  end,
  GetFileInfo = linux.FileInfo,
  GetFileAttr = function(path) local t=linux.FileInfo(path); return t and t.FileAttributes end,
  CreateDir = linux.CreateDir,
  Sleep = linux.Sleep,
  IsProcess64bit = function() return linux.is64bit end,
}
far = {
  Flags = linux.Flags, MacroCallFar = linux.MacroCallFar, MacroCallToLua = linux.MacroCallToLua, MacroGetArea = linux.MacroGetArea,
  RecursiveSearch = linux.RecursiveSearch, ConvertPath = linux.Absolute,
  ProcessName = linux.ProcessName, GetMsg = linux.GetMsg, Message = linux.Message,
  PluginStartupInfo = function() return {ModuleDir=linux.dir} end,
  Menu = linux.Menu,
  SetErrorMode = function() end,

  LStricmp = function(s,t) s,t=s:lower(),t:lower(); return s<t and -1 or s>t and 1 or 0 end,
}
utf8 = { upper=string.upper }
function win.Uuid(s)
  local hex = s:match("^(%x%x%x%x%x%x%x%x%-%x%x%x%x%-%x%x%x%x%-%x%x%x%x%-%x%x%x%x%x%x%x%x%x%x%x%x)$")
  local order = {4,3,2,1,6,5,8,7,9,10,11,12,13,14,15,16}
  if hex then
    hex = hex:gsub("-", "")
    local bytes={}
    for _,i in ipairs(order) do bytes[#bytes+1]=string.char(tonumber(hex:sub(2*i-1,2*i),16)) end
    return table.concat(bytes)
  elseif #s==16 then
    local bytes={}
    for _,i in ipairs(order) do bytes[#bytes+1]=("%02x"):format(s:byte(i)) end
    return table.concat(bytes):gsub("^(........)(....)(....)(....)(............)$", "%1-%2-%3-%4-%5")
  end
end
function far.AdvControl(cmd)
  if cmd=="ACTL_GETFARRECT" or cmd==far.Flags.ACTL_GETFARRECT then
    return {Left=0,Top=0,Right=linux.MacroCallFar(0x80800)-1,Bottom=linux.MacroCallFar(0x80801)-1}
  elseif cmd=="ACTL_GETWINDOWINFO" or cmd==far.Flags.ACTL_GETWINDOWINFO then
    local area=far.MacroGetArea()
    local types={[2]=2,[3]=3,[4]=4,[7]=5,[8]=5,[9]=6}
    return {Flags=(area==4 or area==7 or area==8) and far.Flags.WIF_MODAL or 0, Type=types[area] or far.Flags.WTYPE_PANELS}
  end
end
function linux.BreakKey(s)
  local mods=0
  local vk={ PRIOR=33, NEXT=34, RETURN=13, ESCAPE=27, INSERT=45, DELETE=46 }
  for part in s:upper():gmatch("[^+]+") do
    if part=="C" then mods=mods+8
    elseif part=="A" then mods=mods+2
    elseif part=="S" then mods=mods+16
    elseif #part==1 then return part:byte(),mods
    elseif vk[part] then return vk[part],mods
    else
      local f=tonumber(part:match("^F(%d+)$"))
      if f and f>=1 and f<=24 then return 0x6F+f,mods end
    end
  end
end
far.MacroLoadAll = function(paths)
  return export.Open(far.Flags.OPEN_LUAMACRO, far.Flags.MCT_LOADMACROS, true, paths)
end
panel = {CheckPanelsExist=function() return true end}
editor = {Editor=linux.Editor, GetFileName=function() return linux.FileName(true) end}
viewer = {GetFileName=function() return linux.FileName(false) end}
export = {}
-- Far's settings subkeys and names may contain path separators. Encode each
-- component separately before storing the byte string serialized by api.lua.
local function component(s)
  return "k" .. s:gsub(".", function(c) return ("%02x"):format(c:byte()) end)
end
function far.CreateSettings(_, location)
  local base = join(profile, "Macros", ".settings", location == "PSL_LOCAL" and "local" or "roaming")
  local subkeys = {}
  local function subkey_path(key)
    local path = join(base, component(key))
    subkeys[path] = true
    return path
  end
  return {
    OpenSubkey=function(_, _, key)
      local path=subkey_path(key)
      return linux.FileInfo(path) and path
    end,
    CreateSubkey=function(_, _, key)
      local path=subkey_path(key)
      return linux.CreateDir(path) and path
    end,
    Set=function(_, path, name, _, bytes)
      if not subkeys[path] then return false end
      return linux.WriteFile(join(path, component(name)), bytes)
    end,
    Get=function(_, path, name)
      if not subkeys[path] then return nil end
      local file=io.open(join(path, component(name)), "rb")
      if file then local data=file:read("*a"); file:close(); return data end
    end,
    Delete=function(_, path, name)
      if not subkeys[path] then return false end
      if name then return os.remove(join(path, component(name))) end
      return linux.RemoveTree(path)
    end,
    Free=function() end,
  }
end
string.utf8valid = linux.Utf8Valid
win.MultiByteToWideChar = function() return nil end
win.GetACP = function() return 65001 end
assert(loadfile(join(linux.dir, "luamacro.lua")))(true)
assert(export and export.Open, "LuaMacro initialization failed")
