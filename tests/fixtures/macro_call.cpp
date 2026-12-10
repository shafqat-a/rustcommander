// A real Far module returning a typed, multi-value result with explicit ownership.
#include <plugin.hpp>
#include <cwchar>
#include <cstdio>
#include <cstdlib>
static const GUID id={0x81a88f93,0x1014,0x4650,{0xbc,0xc5,0x79,0x23,0x72,0x6b,0x7c,0xb4}};
extern "C" void GetGlobalInfoW(GlobalInfo* info) {
    info->Guid=id; info->Title=L"Macro call test";info->Description=L"Macro call result lifetime";info->Author=L"Test";
}
static void release(void *context,FarMacroValue *values,size_t count) {
    if(values && count==6 && context==values) {
        if(FILE *marker=fopen("macro-call-released","a")) {fputc('x',marker);fclose(marker);}
        delete[] values;
    }
}
extern "C" void *OpenW(const OpenInfo *info) {
    if(info->OpenFrom!=OPEN_FROMMACRO) return nullptr;
    auto arg=reinterpret_cast<const OpenMacroInfo*>(info->Data);
    if(!arg || arg->StructSize!=sizeof(*arg) || !arg->Count || arg->Values[0].Type!=FMVT_STRING) return nullptr;
    if(!wcscmp(arg->Values[0].String,L"yes")) return reinterpret_cast<void*>(1);
    if(arg->Count!=5 || wcscmp(arg->Values[0].String,L"λ") || arg->Values[1].Type!=FMVT_DOUBLE ||
       arg->Values[1].Double!=7.5 || arg->Values[2].Type!=FMVT_BOOLEAN || !arg->Values[2].Boolean ||
       arg->Values[3].Type!=FMVT_NIL || arg->Values[4].Type!=FMVT_BINARY || arg->Values[4].Binary.Size!=3)
        return nullptr;
    auto values=new FarMacroValue[6]{L"Ж",false,FarMacroValue(),7.5,FarMacroValue(FMVT_INTEGER,9007199254740993LL),arg->Values[4]};
    static FarMacroCall result;
    result={sizeof(result),6,values,release,values};
    return &result;
}
// Consume a distinguishable editor key so recording and playback can each prove
// Far's NoSendKeysToPlugins behavior without depending on other modules.
extern "C" intptr_t ProcessEditorInputW(const ProcessEditorInputInfo *input) {
    return input->Rec.Event.KeyEvent.uChar.UnicodeChar == 'z';
}
