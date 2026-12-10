#ifdef DIRECTORY_VETO
#define DIRECTORY
#endif
#include <stdint.h>
#include <stddef.h>
#include <wchar.h>
#include <string.h>
#include <stdio.h>
struct Global {size_t size; uint32_t versions[10]; unsigned char id[16]; const wchar_t *title,*descr,*author; void *instance;};
static int h, child, close_seen;
static void log_event(char event){FILE *f=fopen(LOG_PATH,"a"); if(f){fputc(event,f); fclose(f);}}
void GetGlobalInfoW(struct Global *g){g->id[0]=29;g->title=L"Native panel";g->descr=L"Test panel";g->author=L"Test";}
typedef intptr_t (*Control)(void *, int, intptr_t, void *);
static Control control;
struct Startup {size_t size;const wchar_t *module;void *slots[33];};
void SetStartupInfoW(const struct Startup *p){control=(Control)p->slots[3];}
struct PanelInfo {size_t size;void *handle;uint8_t guid[16];uint64_t flags;size_t count,selected;int32_t rect[4];size_t current,top;intptr_t view;int32_t type,sort;};
void GetPluginInfoW(void *p){}
void *OpenW(const void *p){return &h;}
struct User {void *data; void (*release)(void *,const void *);};
struct Item {uint32_t times[8];uint64_t size,allocation; const wchar_t *name,*alt,*description,*owner;void *custom;size_t cols;uint64_t flags;struct User user;uintptr_t attr,links,crc,reserved[2];};
struct Get {size_t size;void *handle;struct Item *item;size_t count;uint64_t mode;void *instance;};
struct Free {size_t size;void *handle;struct Item *item;size_t count;void *instance;};
struct Close {size_t size;void *handle,*instance;};
struct Input {size_t size;void *handle; uint16_t type,pad; int32_t down; uint16_t repeat,vk,scan,ch; uint32_t mods; void *instance;};
struct FreeInfo {size_t size;void *handle;};
static void release(void *data,const void *p){const struct FreeInfo *f=p;if(data==&h && f->handle==&h && f->size==sizeof(*f)) log_event('K');}
intptr_t GetFindDataW(struct Get *g){
    static struct Item item;
#ifdef FAIL_LISTING
    return 0;
#endif
    if(g->size!=sizeof(*g)||g->handle!=&h)return 0;
    item.name=L"α.beta";
#ifdef DIRECTORY
    item.name=child?L"in folder":L"folder";item.attr=child?0:16;
#endif
    item.description=L"owned";item.size=123;item.user=(struct User){&h,release};g->item=&item;g->count=1;return 1;
}
void FreeFindDataW(const struct Free *g){if(g->size==sizeof(*g)&&g->handle==&h&&g->count==1)log_event('F');}
#ifdef QUERY_METADATA
static intptr_t metadata_key(const struct Input *i);
#endif
intptr_t ProcessPanelInputW(const struct Input *i){
#ifdef QUERY_METADATA
if(i->vk==0x73) return metadata_key(i);
#endif
if(i->size==sizeof(*i)&&i->handle==&h&&i->type==1&&i->vk==0x73){struct PanelInfo info={.size=sizeof(info)};
if(control && control(&h,1,0,&info) && info.handle==&h && info.guid[0]==29 && info.count==1 && info.current==0 && (info.flags&0x2000)
 && control((void *)-1,27,0,NULL) && control(&h,6,0,(void*)1) && control(&h,28,0,NULL) && control(&h,2,1,NULL) && control(&h,3,0,NULL)) log_event('I');
return 1;}return 0;}
void ClosePanelW(const struct Close *p){if(p->size==sizeof(*p)&&p->handle==&h)log_event('C');}

#ifdef DIRECTORY
struct OpenPanelInfo {
 size_t size; void *handle; uint64_t flags; const wchar_t *host,*dir,*format,*title;
 void *info;size_t info_count;void *descs;size_t desc_count;void *modes;size_t mode_count;
 intptr_t start_mode;int start_sort;intptr_t order;void *keybar,*shortcut;uint64_t free_size;struct User user;void *instance;
};
struct DirInfo {size_t size;void *handle;const wchar_t *dir;intptr_t reserved;uint64_t mode;struct User user;void *instance;};
struct PanelEvent {size_t size;intptr_t event;void *param,*handle,*instance;};
void GetOpenPanelInfoW(struct OpenPanelInfo *i){if(i->size==sizeof(*i)&&i->handle==&h){i->flags=8;i->dir=child?L"folder":L"";i->title=L"Fixture title";}}
intptr_t SetDirectoryW(const struct DirInfo *i){
 if(i->size!=sizeof(*i)||i->handle!=&h)return 0;
 if(!wcscmp(i->dir,L"folder") && i->user.data==&h){child=1;log_event('D');return 1;}
 if(!wcscmp(i->dir,L"..") && child){child=0;log_event('U');return 1;}return 0;
}
intptr_t ProcessPanelEventW(const struct PanelEvent *p){
 if(p->size==sizeof(*p)&&p->event==3&&p->handle==&h){log_event('V');return close_seen++==0;}
 return 0;
}
#endif

#ifdef MAKE_DIRECTORY
struct MakeDir {size_t size; void *handle; const wchar_t *name; uint64_t mode; void *instance;};
intptr_t MakeDirectoryW(struct MakeDir *info){
    static unsigned calls;
    if(info->size!=sizeof(*info) || info->handle!=&h || !info->name || *info->name || info->mode || info->instance) return 0;
    log_event('M');
    info->name=L"α.beta";
    return ++calls==1 ? 1 : calls==2 ? -1 : 0;
}
#endif

#ifdef QUERY_METADATA
#include <stdlib.h>
struct QueryDir {size_t size; const wchar_t *name,*param; uint8_t guid[16]; const wchar_t *file;};
struct QueryOpen {size_t size; void *handle;uint64_t flags; const wchar_t *host,*dir,*format,*title;};
void GetOpenPanelInfoW(struct QueryOpen *p){p->host=L"pack.zip";p->dir=L"inside";p->format=L"ZIP";}
static intptr_t metadata_key(const struct Input *i){
  void *passive=(void *)-2;
  struct PanelInfo p={.size=sizeof(p)};
  wchar_t text[2]={0};
  if(!control(passive,1,0,&p)||p.handle||!(p.flags&32)||(p.flags&0x2800)||p.count<1) return 0;
  if(control(passive,20,0,NULL)||!control(&h,20,0,NULL)) return 0;
  if(control((void*)-1,31,2,text)!=4||wcscmp(text,L"Z")||control(passive,32,0,NULL)!=1) return 0;
  intptr_t bytes=control(passive,24,0,NULL);
  if(bytes < (intptr_t)sizeof(struct QueryDir)) return 0;
  struct QueryDir *dir=calloc(1,bytes);
  dir->size=sizeof(*dir);
  int ok=control(passive,24,bytes,dir)==bytes && dir->name && wcsstr(dir->name,L"passive") && !*dir->param && !*dir->file;
  free(dir);
  if(ok)log_event('Q');
  return 1;
}
#endif
