// Linux implementation of the LuaFar services used by the upstream macro engine.
#include <panel.hpp>
#include <unistd.h>
extern "C" {
#include <lua.h>
#include <lauxlib.h>
#include <lualib.h>
int luaopen_lpeg(lua_State *);
int luaopen_bit64(lua_State *);
int bit64_push(lua_State *,int64_t);
int bit64_getvalue(lua_State *,int,int64_t *);

}
#include <algorithm>

#include <cstdio>
#include <sstream>
#include <cstring>
#include <climits>
#include <cstdlib>
#include <filesystem>
#include <fnmatch.h>

#include <set>
#include <chrono>
#include <thread>
#include <string>
#include <vector>

namespace fs = std::filesystem;
static const GUID id={0x4ebbefc8,0x2084,0x4b7f,{0x94,0xc0,0x69,0x2c,0xe1,0x36,0x89,0x4d}};
static lua_State *L;
static PluginStartupInfo host;
static std::vector<FarMacroValue> output;
static std::vector<std::wstring> result_strings;
static std::wstring wide_text(const std::string& bytes) {
    try {return linux_panel::wide(bytes);}
    catch(const std::runtime_error&) {return L"\uFFFD";}
}
static int utf8_valid(lua_State *l) {
    size_t size;
    auto bytes=luaL_checklstring(l,1,&size);
    try {
        auto text=linux_panel::wide(std::string(bytes,size));
        lua_pushboolean(l,true); lua_pushinteger(l,text.size());
    } catch(const std::runtime_error&) {
        lua_pushboolean(l,false); lua_pushinteger(l,0);
    }
    return 2;
}
static bool invoke(lua_State *l,int argc,int results) {
    if (!lua_pcall(l,argc,results,0)) return true;
    fprintf(stderr,"LuaMacro: %s\n",lua_tostring(l,-1));
    lua_pop(l,1);
    return false;
}
static void push_wide(lua_State *l,const wchar_t *s) {
    if (!s) {lua_pushnil(l); return;}
    auto value=linux_panel::utf8(s);
    lua_pushlstring(l,value.data(),value.size());
}
static void push_value(lua_State *l,const FarMacroValue &v) {
    switch(v.Type) {
        case FMVT_DOUBLE: lua_pushnumber(l,v.Double); break;
        case FMVT_INTEGER: bit64_push(l,v.Integer); break;
        case FMVT_MBSTRING: lua_pushstring(l,v.MBString);break;
        case FMVT_BINARY:
            lua_createtable(l,0,1);
            lua_pushlstring(l,static_cast<const char*>(v.Binary.Data),v.Binary.Size);
            lua_setfield(l,-2,"__binary");
            break;
        case FMVT_BOOLEAN: lua_pushboolean(l,v.Boolean!=0); break;
        case FMVT_STRING: push_wide(l,v.String); break;
        default: lua_pushnil(l);
    }
}
static FarMacroValue read_value(lua_State *l,int index,std::wstring &storage) {
    switch(lua_type(l,index)) {
        case LUA_TNUMBER: return FarMacroValue(lua_tonumber(l,index));
        case LUA_TBOOLEAN: return FarMacroValue(lua_toboolean(l,index)!=0);
        case LUA_TSTRING: {
            size_t n=0;
            auto text=lua_tolstring(l,index,&n);
            storage=wide_text(std::string(text,n));
            return FarMacroValue(storage.c_str());
        }
        default: return FarMacroValue();
    }
}
static int macro_area(lua_State *l) {
    lua_pushnumber(l,host.MacroControl?host.MacroControl(&id,MCTL_GETAREA,0,nullptr):static_cast<intptr_t>(MACROAREA_SHELL));
    return 1;
}
static void receive(void *context,FarMacroValue *values,size_t count) {
    auto l=static_cast<lua_State*>(context);
    for(size_t i=0;i<count;i++) push_value(l,values[i]);
}
// LuaMacro expects a userdata token for a multi-value plugin response.
// Copy it before the host invokes the target module's release callback.
static void receive_plugin(void *context,FarMacroValue *values,size_t count) {
    auto l=static_cast<lua_State*>(context);
    if(count!=1 || values[0].Type!=FMVT_POINTER) {receive(context,values,count);return;}
    auto result=static_cast<const FarMacroCall*>(values[0].Pointer);
    if(!result || result->Count>INT_MAX || !lua_checkstack(l,5)) {lua_pushboolean(l,false);return;}
    auto n=static_cast<int>(result->Count);
    *static_cast<int*>(lua_newuserdata(l,sizeof(int)))=n;
    luaL_newmetatable(l,"LuaMacro.pluginResult");lua_setmetatable(l,-2);
    lua_createtable(l,n,0);
    for(int i=0;i<n;i++){push_value(l,result->Values[i]);lua_rawseti(l,-2,i+1);}
    lua_setfenv(l,-2);
}
static int unpack_plugin(lua_State *l) {
    auto n=*static_cast<int*>(luaL_checkudata(l,1,"LuaMacro.pluginResult"));
    if(n==INT_MAX || !lua_checkstack(l,n+1)) return luaL_error(l,"too many plugin results");
    lua_getfenv(l,1);
    int table=lua_gettop(l);
    for(int i=0;i<n;i++)lua_rawgeti(l,table,i+1);
    return n;
}
static int call_far(lua_State *l) {
    int code=luaL_checkint(l,1), top=lua_gettop(l);
    auto priv=static_cast<const MacroPrivateInfo*>(host.Private);
    if (!priv || !priv->CallFar) return 0;
    std::vector<FarMacroValue> args;
    std::vector<std::wstring> strings(top);
    std::vector<std::string> binaries(top);
    for(int i=2;i<=top;i++) {
        auto value=read_value(l,i,strings[i-1]);
        if(code==0x80c4f && lua_istable(l,i)) {
            lua_pushliteral(l,"__binary");lua_rawget(l,i);
            if(lua_type(l,-1)==LUA_TSTRING) {
                size_t size=0;const char* data=lua_tolstring(l,-1,&size);
                auto& bytes=binaries[i-1]; bytes.assign(data,size);
                value.Type=FMVT_BINARY;value.Binary={bytes.data(),size};
            }
            lua_pop(l,1);
        } else if(lua_type(l,i)==LUA_TUSERDATA) {
            int64_t v;
            if(bit64_getvalue(l,i,&v)) value=FarMacroValue(static_cast<long long>(v));
        }
        args.push_back(value);
    }
    FarMacroCall call{sizeof(call),args.size(),args.data(),code==0x80c4f?receive_plugin:receive,l};
    priv->CallFar(code,&call);
    return lua_gettop(l)-top;
}
static int file_info(lua_State *l) {
    std::error_code e;
    auto info=fs::status(luaL_checkstring(l,1),e);
    if (e || !fs::exists(info)) return 0;
    lua_newtable(l); lua_pushstring(l,fs::is_directory(info)?"d":"a"); lua_setfield(l,-2,"FileAttributes");
    return 1;
}
static int mkdirs(lua_State *l) {
    std::error_code e;
    fs::create_directories(luaL_checkstring(l,1),e);
    lua_pushboolean(l,!e);
    return 1;
}
static int write_file(lua_State *l) {
    const char *path=luaL_checkstring(l,1);
    size_t size=0;
    const char *bytes=luaL_checklstring(l,2,&size);
    std::string temp=std::string(path)+".XXXXXX";
    int fd=mkstemp(temp.data());
    if(fd<0) {lua_pushboolean(l,false);return 1;}
    FILE *file=fdopen(fd,"wb");
    bool ok=false;
    if(file) {
        ok=fwrite(bytes,1,size,file)==size;
        ok=fclose(file)==0 && ok;
    } else {close(fd);}
    if(ok) ok=rename(temp.c_str(),path)==0;
    if(!ok) unlink(temp.c_str());
    lua_pushboolean(l,ok);
    return 1;
}
static int remove_tree(lua_State *l) {
    std::error_code e;
    auto removed=fs::remove_all(luaL_checkstring(l,1),e);
    lua_pushboolean(l,removed && !e);
    return 1;
}
static int absolute(lua_State *l) {
    std::error_code e;
    auto path=fs::absolute(luaL_checkstring(l,1),e);
    if(e) return 0;
    lua_pushstring(l,path.c_str());
    return 1;
}
static bool matches(const std::string &patterns,const std::string &name) {
    size_t start=0;
    while(start<patterns.size()) {
        auto end=patterns.find_first_of(",;",start);
        if(fnmatch(patterns.substr(start,end-start).c_str(),name.c_str(),FNM_CASEFOLD)==0) return true;
        if(end==std::string::npos) break;
        start=end+1;
    }
    return false;
}
static int match_name(lua_State *l) {
    lua_pushboolean(l,matches(luaL_checkstring(l,2),fs::path(luaL_checkstring(l,3)).filename()));
    return 1;
}
static int recursive_search(lua_State *l) {
    fs::path root=luaL_checkstring(l,1);
    std::string patterns=luaL_checkstring(l,2);
    luaL_checktype(l,3,LUA_TFUNCTION);
    int flags=luaL_optint(l,4,0),top=lua_gettop(l);
    std::set<fs::path> visited;
    std::vector<fs::path> dirs{root}, files;
    while(!dirs.empty()) {
        auto dir=dirs.back(); dirs.pop_back();
        std::error_code e;
        auto canonical=fs::canonical(dir,e);
        if(e || !visited.insert(canonical).second) continue;
        fs::directory_iterator it(dir,fs::directory_options::skip_permission_denied,e),end;
        for(;!e && it!=end;it.increment(e)) {
            std::error_code status;
            if(it->is_directory(status)) {
                if((flags&FRS_RECUR) && ((flags&FRS_SCANSYMLINK) || !it->is_symlink(status))) dirs.push_back(it->path());
            } else if(it->is_regular_file(status) && matches(patterns,it->path().filename())) files.push_back(it->path());
        }
    }
    std::sort(files.begin(),files.end());
    for(const auto& p:files) {
        lua_pushvalue(l,3); lua_newtable(l); lua_pushliteral(l,"a"); lua_setfield(l,-2,"FileAttributes");
        lua_pushstring(l,p.c_str());
        for(int i=5;i<=top;i++) lua_pushvalue(l,i);
        if(!invoke(l,2+std::max(0,top-4),0)) break;
    }
    return 0;
}
static int filename(lua_State *l) {
    bool edit=lua_toboolean(l,1);
    intptr_t n=edit ? (host.EditorControl?host.EditorControl(-1,ECTL_GETFILENAME,0,nullptr):0)
                    : (host.ViewerControl?host.ViewerControl(-1,VCTL_GETFILENAME,0,nullptr):0);
    if(n<=0) return 0;
    std::vector<wchar_t> out(n);
    if(edit) host.EditorControl(-1,ECTL_GETFILENAME,n,out.data());
    else host.ViewerControl(-1,VCTL_GETFILENAME,n,out.data());
    push_wide(l,out.data()); return 1;
}
static int get_msg(lua_State *l) {
    push_wide(l,host.GetMsg?host.GetMsg(&id,luaL_checkint(l,1)):L"");
    return 1;
}
static int show_menu(lua_State *l) {
    if(!host.Menu) return 0;
    luaL_checktype(l,1,LUA_TTABLE);
    luaL_checktype(l,2,LUA_TTABLE);
    lua_getfield(l,1,"Title");
    auto title=wide_text(luaL_optstring(l,-1,""));lua_pop(l,1);
    lua_getfield(l,1,"SelectIndex");int selected=lua_tointeger(l,-1);lua_pop(l,1);
    lua_getfield(l,1,"MaxHeight");int height=lua_tointeger(l,-1);lua_pop(l,1);
    lua_getfield(l,1,"Id");size_t guid_size=0;auto guid=lua_tolstring(l,-1,&guid_size);
    GUID menu_id{};if(guid_size==sizeof(menu_id)) memcpy(&menu_id,guid,guid_size);
    lua_pop(l,1);
    const size_t count=lua_objlen(l,2);
    std::vector<FarMenuItem> rows(count);
    std::vector<std::wstring> labels(count);
    for(size_t i=0;i<count;i++) {
        lua_rawgeti(l,2,i+1);
        lua_getfield(l,-1,"text");
        labels[i]=wide_text(luaL_optstring(l,-1,""));lua_pop(l,1);
        rows[i].Text=labels[i].c_str();
        if((int)i+1==selected) rows[i].Flags|=MIF_SELECTED;
        for(auto pair:{std::make_pair("separator",MIF_SEPARATOR),{"checked",MIF_CHECKED},{"disabled",MIF_DISABLE},{"hidden",MIF_HIDDEN}}) {
            lua_getfield(l,-1,pair.first);
            if(lua_toboolean(l,-1)) rows[i].Flags|=pair.second;
            lua_pop(l,1);
        }
        lua_pop(l,1);
    }
    size_t nkeys=lua_istable(l,3)?lua_objlen(l,3):0;
    std::vector<FarKey> breaks;
    std::vector<int> indices;
    for(size_t i=0;i<nkeys;i++) {
        lua_rawgeti(l,3,i+1);
        lua_getfield(l,-1,"BreakKey");
        if(lua_isstring(l,-1)) {
            lua_getglobal(l,"linux");lua_getfield(l,-1,"BreakKey");lua_remove(l,-2);lua_pushvalue(l,-2);
            if(invoke(l,1,2)) {
                if(lua_isnumber(l,-2)) {
                    breaks.push_back({(WORD)lua_tointeger(l,-2),(DWORD)lua_tointeger(l,-1)});
                    indices.push_back(i+1);
                }
                lua_pop(l,2);
            }
        }
        lua_pop(l,2);
    }
    breaks.push_back({});
    intptr_t matched=-1;
    intptr_t i=host.Menu(&id,&menu_id,-1,-1,height,FMENU_SHOWAMPERSAND|FMENU_WRAPMODE,title.c_str(),
                        nullptr,nullptr,breaks.data(),&matched,rows.data(),count);
    if(i<0 || (size_t)i>=count) return 0;
    if(matched>=0 && (size_t)matched<indices.size()) lua_rawgeti(l,3,indices[matched]);
    else lua_rawgeti(l,2,i+1);
    lua_pushinteger(l,i+1);
    return 2;
}
static int show_message(lua_State *l) {
    const char *text=luaL_optstring(l,1,""),*title=luaL_optstring(l,2,"LuaMacro");
    std::vector<std::wstring> fields{wide_text(title)};
    std::stringstream lines{text};
    for(std::string line;std::getline(lines,line);) fields.push_back(wide_text(line=="\1"?"":line));
    if(fields.size()==1) fields.emplace_back();
    FARMESSAGEFLAGS flags=FMSG_MB_OK;
    int nbuttons=0;
    if(lua_isstring(l,3)) {
        flags=0;
        std::stringstream buttons{lua_tostring(l,3)};
        for(std::string button;std::getline(buttons,button,';');) {
            fields.push_back(wide_text(button));nbuttons++;
        }
    }
    if(strchr(luaL_optstring(l,4,""),'w')) flags|=FMSG_WARNING;
    std::vector<const wchar_t*> items;
    for(const auto& field:fields) items.push_back(field.c_str());
    auto result=host.Message?host.Message(&id,nullptr,flags,nullptr,items.data(),items.size(),nbuttons):-1;
    if(result<0) fprintf(stderr,"LuaMacro: %s\n",text);
    lua_pushnumber(l,result+1);return 1;
}
static int open_editor(lua_State *l) {
    if(!host.Editor) return 0;
    auto path=wide_text(luaL_checkstring(l,1));
    if(!lua_istable(l,7)) {lua_pushinteger(l,EEC_OPEN_ERROR);return 1;}
    lua_getfield(l,7,"EF_NONMODAL");
    auto flags=lua_toboolean(l,-1)?EF_NONMODAL:EF_NONE;lua_pop(l,1);
    lua_pushinteger(l,host.Editor(path.c_str(),nullptr,-1,-1,-1,-1,flags,luaL_optint(l,8,1),1,65001));
    return 1;
}
static int sleep_ms(lua_State *l) {
    int ms=luaL_checkint(l,1);
    if(ms>0) std::this_thread::sleep_for(std::chrono::milliseconds(ms));
    return 0;
}
static void init_linux(lua_State *l,const fs::path &module) {
    luaL_openlibs(l);
    luaopen_bit64(l); lua_pop(l,1);
    lua_getglobal(l,"package"); lua_getfield(l,-1,"preload");
    lua_pushcfunction(l,luaopen_lpeg); lua_setfield(l,-2,"lpeg"); lua_pop(l,2);
    const luaL_Reg functions[]={{"MacroCallFar",call_far},{"MacroCallToLua",unpack_plugin},{"MacroGetArea",macro_area},
      {"RecursiveSearch",recursive_search},{"FileInfo",file_info},{"CreateDir",mkdirs},
      {"Absolute",absolute},{"ProcessName",match_name},{"FileName",filename},
      {"WriteFile",write_file},{"RemoveTree",remove_tree},{"Utf8Valid",utf8_valid},
      {"GetMsg",get_msg},{"Message",show_message},{"Menu",show_menu},{"Editor",open_editor},{"Sleep",sleep_ms},{nullptr,nullptr}};
    luaL_register(l,"linux",functions);
    lua_pushstring(l,module.c_str());lua_setfield(l,-2,"dir");
    lua_pushboolean(l,sizeof(void*)==8);lua_setfield(l,-2,"is64bit");
    lua_newtable(l);
#define FLAG(v) lua_pushnumber(l,v);lua_setfield(l,-2,#v)
#include "flags.inc"
#undef FLAG
    lua_setfield(l,-2,"Flags"); lua_pop(l,1);
}
extern "C" void lm_global(GlobalInfo *g) {
    g->Guid=id; g->Title=L"LuaMacro";g->Description=L"Far macros in Lua";g->Author=L"Shmuel Zeigerman & Far Group";
    g->Version={3,0,0,945,VS_RELEASE};g->MinFarVersion={3,0,0,6723,VS_RELEASE};
}
extern "C" void lm_start(const PluginStartupInfo *h) {
    host=*h;
    L=luaL_newstate();if(!L) return;
    auto dir=fs::path(linux_panel::utf8(h->ModuleName)).parent_path();
    init_linux(L,dir);
    auto path=dir/"linux.lua";
    if(luaL_loadfile(L,path.c_str())) {
        fprintf(stderr,"LuaMacro: %s\n",lua_tostring(L,-1));
    } else if(invoke(L,0,0)) {
        return;
    }
    lua_close(L); L=nullptr;
}
extern "C" void lm_info(PluginInfo *p) {
    p->Flags=PF_PRELOAD|PF_FULLCMDLINE|PF_EDITOR|PF_VIEWER|PF_DIALOG;
    if(L) {
        static const GUID browser={0xef6d67a2,0x59f7,0x4df3,{0x95,0x2e,0xf9,0x04,0x98,0x77,0xb4,0x92}};
        static const wchar_t *const labels[]={L"Macro Browser"};
        p->PluginMenu={&browser,labels,1};
        p->CommandPrefix=L"lm:macro:lua:moon:luas:moons";
    }
}
extern "C" void *lm_open(const OpenInfo *info) {
    if(!L) return nullptr;
    lua_getglobal(L,"export");lua_getfield(L,-1,"Open");lua_remove(L,-2);
    lua_pushinteger(L,info->OpenFrom);
    if(info->OpenFrom==OPEN_COMMANDLINE) {
        auto args=reinterpret_cast<const OpenCommandLineInfo*>(info->Data);
        lua_pushnil(L);push_wide(L,args?args->CommandLine:nullptr);invoke(L,3,0);return nullptr;
    }
    if(info->OpenFrom==OPEN_PLUGINSMENU || info->OpenFrom==OPEN_EDITOR || info->OpenFrom==OPEN_VIEWER || info->OpenFrom==OPEN_DIALOG) {
        lua_pushlstring(L,reinterpret_cast<const char*>(info->Guid),sizeof(GUID));
        invoke(L,2,0);return nullptr;
    }
    if(info->OpenFrom!=OPEN_LUAMACRO || !info->Data) {lua_pop(L,2);return nullptr;}
    auto macro=reinterpret_cast<OpenMacroPluginInfo*>(info->Data);
    auto call=macro->Data;
    int count=call?static_cast<int>(call->Count):0;
    lua_pushinteger(L,macro->CallType);
    for(int i=0;i<count;i++) push_value(L,call->Values[i]);
    if(call && call->Callback) call->Callback(call->CallbackData,call->Values,call->Count);
    if(!invoke(L,2+count,2))return nullptr;
    if(!lua_toboolean(L,-2)) {lua_pop(L,2);return nullptr;}
    macro->Ret.ReturnType=lua_type(L,-2)==LUA_TNUMBER?lua_tointeger(L,-2):1;
    if(lua_istable(L,-2)) {lua_pop(L,1);lua_pushvalue(L,-1);}
    int n=0;
    if(lua_istable(L,-1)) {
        lua_getfield(L,-1,"n");
        n=lua_type(L,-1)==LUA_TNUMBER?std::max(0,(int)lua_tointeger(L,-1)):(int)lua_objlen(L,-2);
        lua_pop(L,1);
    }
    output.clear();result_strings.resize(n);
    for(int i=0;i<n;i++){
        lua_rawgeti(L,-1,i+1);
        output.push_back(read_value(L,-1,result_strings[i]));lua_pop(L,1);
    }
    macro->Ret.Count=output.size();macro->Ret.Values=output.data();
    lua_pop(L,2);
    return reinterpret_cast<void*>(1);
}
extern "C" void lm_exit(const ExitInfo *) {
    if(!L) return;
    lua_getglobal(L,"export");lua_getfield(L,-1,"ExitFAR");
    if(lua_isfunction(L,-1)) invoke(L,0,0);
    lua_close(L);L=nullptr;
}
