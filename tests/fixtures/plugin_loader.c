#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <wchar.h>

struct Global { size_t size; uint32_t min[5], version[5], guid[4]; const wchar_t *title,*description,*author; void *instance; };
struct Menu { const uint32_t (*guids)[4]; const wchar_t *const *labels; size_t count; };
struct Info { size_t size; uint64_t flags; struct Menu disk,menu,config; const wchar_t *prefix; void *instance; };
struct Startup { size_t size; const wchar_t *path; void *slots[33]; };
struct Open { size_t size; int from; const uint32_t *guid; intptr_t data; void *instance; };
struct Configure { size_t size; const uint32_t *guid; void *instance; };
static int ready;
struct Exit {size_t size; void *instance;};
void ExitFARW(const struct Exit *info) {
    if (info->size==sizeof(*info) && !info->instance) {
        FILE *f=fopen(EXIT_MARKER,"a"); if(f) { fputs("exit\n",f); fclose(f); }
    }
}
void GetGlobalInfoW(struct Global *info) {
    info->title=L"Δ load"; info->description=L"Native loader"; info->author=L"Test";
    info->guid[0]=5;
#ifdef TOO_NEW
    info->min[0]=4;
#endif
}
void SetStartupInfoW(const struct Startup *info) {
    ready=info->size==sizeof(*info) && info->path && wcsstr(info->path,L".so")
        && info->slots[13] && info->slots[24];
}
void GetPluginInfoW(struct Info *info) {
    static const uint32_t guids[][4]={{19}};
    static const wchar_t *labels[]={L"π command"};
    if(ready) { info->menu=(struct Menu){guids,labels,1}; info->config=info->menu; }
}
void *OpenW(const struct Open *info) {
    return (void*)(intptr_t)(info->size==sizeof(*info) && info->from==1 && info->guid[0]==19 && info->data==7?23:0);
}
intptr_t ConfigureW(const struct Configure *info) {
    return info->size==sizeof(*info) && info->guid[0]==19;
}
