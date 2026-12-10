#include <stdint.h>
#include <stddef.h>
#include <wchar.h>
#include <stdlib.h>
#include <stdio.h>
typedef intptr_t I;
typedef I (*Proc)(void*,I,I,void*);
struct Global {size_t size; uint32_t versions[10],guid[4]; const wchar_t *title,*description,*author;void *instance;};
struct Startup {size_t size;const wchar_t *module;void *slots[33];};
struct Item {int type;I x1,y1,x2,y2,selected;const wchar_t *history,*mask;uint64_t flags;const wchar_t *data;size_t max;I user,reserved[2];};
struct Text {size_t size,len;wchar_t *buf;};
typedef void *(*Init)(const void*,const void*,I,I,I,I,const wchar_t*,const struct Item*,size_t,I,uint64_t,Proc,void*);
static Init init; static I (*run)(void*); static void (*release)(void*); static Proc send,def;
void GetGlobalInfoW(struct Global *g){g->guid[0]=37;g->title=L"Dialog";g->description=L"Checks reentrant dialog messages";g->author=L"Tests";}
void SetStartupInfoW(const struct Startup *s){init=(Init)s->slots[19];run=s->slots[20];release=s->slots[21];send=s->slots[22];def=s->slots[23];}
struct Menu {const void *guids;const wchar_t *const *labels;size_t count;};
struct PluginInfo {size_t size;uint64_t flags;struct Menu disk,menu,config;const wchar_t *prefix;void *instance;};
void GetPluginInfoW(struct PluginInfo *info) {info->prefix=L"testdlg";}
struct ListItem { uint64_t flags; const wchar_t *text; I data, reserved; };
struct List { size_t size, count; struct ListItem *items; };
struct ListPos { size_t size; I selected, top; };
static int closes, list_changes, veto, radio_veto;
static I dlg_proc(void *d,I msg,I item,void *data){
    if(msg==4097 && radio_veto) return 0;
    if(msg==4110){list_changes++;return !veto;}
    if(msg==4117) return closes++==0?0:def(d,msg,item,data);
    if (getenv("RC_DIALOG_RESULT")) return def(d,msg,item,data);
    if(msg==4108) {
        if(item!=0 || data!=(void*)77 || send(d,4,0,NULL)!=77) return 0;
        if(send(d,25,3,NULL)!=1 || send(d,25,4,NULL)!=0 || send(d,25,6,NULL)!=1) return 0;
        if(send(d,26,4,(void*)1)!=4 || send(d,25,3,NULL) || !send(d,25,4,NULL) || !send(d,25,6,NULL)) return 0;
        radio_veto=1;
        if(send(d,26,3,(void*)1)!=4 || !send(d,25,4,NULL)) return 0;
        radio_veto=0;
        if(send(d,26,4,(void*)2)!=4 || send(d,25,4,NULL) || send(d,25,3,NULL)) return 0;
        struct ListPos pos={sizeof(pos),-1,-1};
        if(send(d,30,5,&pos)!=0 || pos.selected!=0 || pos.top!=0) return 0;
        pos.selected=1;
        if(send(d,31,5,&pos)!=3 || list_changes!=1) return 0;
        veto=1; pos.selected=0;
        if(send(d,31,5,&pos)!=3 || send(d,30,5,NULL)!=3 || list_changes!=2) return 0;
        veto=0;
        send(d,11,0,(void*)91);
        struct Text bounded={sizeof(bounded),3,(wchar_t*)L"bounded"};
        if(send(d,15,0,&bounded)!=3 || send(d,7,0,NULL)!=3) return 0;
        send(d,22,0,L"changed");
        struct Text t={sizeof(t),3,(wchar_t[4]){0}};
        if(send(d,7,0,&t)!=3 || wcscmp(t.buf,L"cha") || !send(d,13,1,NULL))return 0;
        if(send(d,1,1,NULL)!=0 || send(d,18,0,NULL)!=1)return 0;
        send(d,1,1,NULL);
    }
    return def(d,msg,item,data);
}
void *OpenW(const void *o){
    if (!init || !run || !release || !send || !def) return NULL;
    uint32_t id[4]={37};
    struct ListItem choices[]={{0x10000,L"First row"}, {0x80000,L"Disabled"}, {0x200000,L"Hidden"}, {0,L"Last row"}};
    struct List list={sizeof(list),4,choices};
    struct Item items[]={
        {.type=4,.flags=1ull<<33,.data=L"original"}, {.type=7,.data=L"Accept",.flags=1ull<<32},
        {.type=0,.data=L"Plugin edit field"},
        {.type=9,.flags=0x400,.selected=1,.data=L"Radio A"}, {.type=9,.data=L"Radio B"},
        {.type=11,.y1=4,.y2=7,.selected=(I)&list,.flags=0x4000000},
        {.type=9,.flags=0x400,.selected=1,.data=L"Separate group"}
    };
    void *d=init(id,id,-1,-1,35,14,NULL,items,sizeof(items)/sizeof(items[0]),0,0,dlg_proc,(void*)77);
    if(d==(void*)-1 || !d) return NULL;
    I result=run(d);
    if(getenv("RC_DIALOG_RESULT")){
        wchar_t text[64]={0};
        struct Text t={sizeof(t),63,text};
        send(d,7,0,&t);
        FILE *out=fopen(getenv("RC_DIALOG_RESULT"),"w");
        if(out){fprintf(out,"%ld %d %ls %ld %ld %d",(long)result,closes,text,(long)send(d,25,4,NULL),(long)send(d,30,5,NULL),list_changes); fclose(out);}
        release(d);
        return NULL;
    }
    int ok=result==1 && closes==2 && send(d,4,0,NULL)==91 && send(d,7,0,NULL)==7;
    release(d);
    return ok && send(d,4,0,NULL)==0?(void*)37:NULL;
}
