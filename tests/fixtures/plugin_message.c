#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>
struct Global { size_t size; uint32_t versions[10]; uint8_t guid[16]; const wchar_t *title,*description,*author; void *instance; };
struct Startup { size_t size; const wchar_t *module; void *fn[33]; };
struct Event { size_t size; intptr_t event; void *param; intptr_t id; void *instance; };
static uint8_t guid[16] = {77};
typedef const wchar_t *(*GetMsg)(const void *,intptr_t);
typedef intptr_t (*Message)(const void *,const void *,uint64_t,const wchar_t *,const wchar_t *const *,size_t,intptr_t);
static GetMsg get_msg;
static Message message;
void GetGlobalInfoW(struct Global *g) {
    g->size=sizeof(*g); g->guid[0]=77;
    g->title=L"Message test"; g->description=L"Exercises modal return value"; g->author=L"Test";
}
void SetStartupInfoW(const struct Startup *s) { message=(Message)s->fn[1]; get_msg=(GetMsg)s->fn[2]; }
void GetPluginInfoW(void *p) { (void)p; }
intptr_t ProcessViewerEventW(const struct Event *e) {
    if (e->event==0 && get_msg && message) {
        const wchar_t *lines[] = {get_msg(guid,0),get_msg(guid,1)};
        intptr_t answer=message(guid,NULL,0x40000,NULL,lines,2,0);
        FILE *log=fopen(getenv("RC_MESSAGE_RESULT"),"w");
        if(log) {fprintf(log,"%ld",(long)answer); fclose(log);}
    }
    return 0;
}
