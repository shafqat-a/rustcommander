#define ProcessPanelInputW unused_input
#include "native_panel.c"
#undef ProcessPanelInputW
#include <stdlib.h>
#include <unistd.h>
struct PanelDir {size_t size; void *handle; uint64_t flags; const wchar_t *host,*dir;};
void GetOpenPanelInfoW(struct PanelDir *p) {p->dir=access(LOG_PATH ".changed",F_OK)==0?L"/other":L"/origin";}
struct Transfer {size_t size; void *handle; struct Item *item;size_t count;int move;const wchar_t *dir;uint64_t mode;void *instance;};
static char bytes[64] = "sample";
static int attempts;
static int filename(const struct Transfer *t,char *path,size_t n) {
    if(t->size!=sizeof(*t) || t->handle!=&h || t->count!=1 || t->move) return 0;
    return snprintf(path,n,"%ls/example.txt",t->dir)>0;
}
intptr_t GetFilesW(struct Transfer *t) {
    char path[4096];
    if(!filename(t,path,sizeof path)||t->item->user.data!=&h||wcscmp(t->item->name,L"α.beta")||wcscmp(t->item->description,L"owned"))return 0;
    log_event(t->mode==5?'V':t->mode==9?'E':'?');
    FILE *f=fopen(path,"w");if(!f)return 0;fputs(bytes,f);fclose(f);
    if(access(LOG_PATH ".sidecar",F_OK)==0) {
        snprintf(path,sizeof path,"%ls/ambiguous.txt",t->dir);
        f=fopen(path,"w");if(f) fclose(f);
    }
    return 1;
}
intptr_t PutFilesW(const struct Transfer *t) {
    char path[4096];
    if(!filename(t,path,sizeof path)||t->mode!=8 || wcscmp(t->item->name,L"example.txt"))return 0;
    if(!attempts++){log_event('N');return 0;}
    FILE *f=fopen(path,"r");if(!f)return 0;
    size_t used=fread(bytes,1,sizeof(bytes)-1,f);bytes[used]=0;fclose(f);
    log_event('P');return 1;
}
