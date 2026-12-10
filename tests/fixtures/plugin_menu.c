#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>
#include <string.h>

typedef unsigned char Guid[16];
struct Global {size_t size; uint32_t versions[10]; Guid guid; const wchar_t *title,*description,*author; void *instance;};
struct Menu {const Guid *guids; const wchar_t *const *names; size_t count;};
struct Plugin {size_t size; uint64_t flags; struct Menu disk,menu,config; const wchar_t *prefix; void *instance;};
struct Open {size_t size; int from; const Guid *guid; intptr_t data; void *instance;};
struct Configure {size_t size; const Guid *guid; void *instance;};

static const Guid hello = {0x97,0x38,0xd4,0x56,0x55,0x2c,0x46,0x45,0xbf,0x97,7,0x57,0x69,0x1f,0xd5,0xd9};
static const Guid command = {42}, options = {91}, disk = {72};
static const wchar_t *const disk_name[] = {L"Example disk"};
static const wchar_t *const command_name[] = {L"Native command"};
static const wchar_t *const config_name[] = {L"Example options"};

void GetGlobalInfoW(struct Global *g) {
    memcpy(g->guid,hello,sizeof hello);
#ifdef SECOND_PLUGIN
    g->guid[0] = 101;
    g->title=L"Second";
#else
    g->title=L"Example";
#endif
    g->description=L"A commands plugin"; g->author=L"Example";
}
void SetStartupInfoW(const void *startup) {(void)startup;}
void GetPluginInfoW(struct Plugin *p) {
#ifdef SECOND_PLUGIN
    p->flags=16;
    p->prefix=L"alias";
    return;
#endif
    p->flags=4;
    p->prefix=L"example:alias";
    p->disk=(struct Menu){&disk,disk_name,1};
    p->menu=(struct Menu){&command,command_name,1};
    p->config=(struct Menu){&options,config_name,1};
}
static void log_event(int from, int guid) {
    FILE *out=fopen(getenv("RC_MENU_LOG"),"a"); if(!out) return;
    fprintf(out,"%d %d\n",from,guid); fclose(out);
}
void *OpenW(const struct Open *o) {
    if(o->from==4) {
        struct Prefix {size_t size; const wchar_t *text;};
        const struct Prefix *cmd=(const struct Prefix *)o->data;
        if(cmd && cmd->size==sizeof(*cmd) && wcscmp(cmd->text,L" file name")==0 && (*o->guid)[0]==0)
            log_event(4,0);
        else if(cmd && cmd->size==sizeof(*cmd) && wcscmp(cmd->text,L"ALIAS: file name")==0)
            log_event(4,1);
    } else if(o->size==sizeof(*o) && o->guid) log_event(o->from,(*o->guid)[0]);
    return NULL;
}
intptr_t ConfigureW(const struct Configure *c) {
    if(c->size==sizeof(*c) && c->guid) log_event(10,(*c->guid)[0]);
    return 1;
}
