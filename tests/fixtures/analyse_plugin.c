#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <wchar.h>
#include <string.h>
#include <plugin.hpp>

static void event(char c) {
    FILE *f = fopen(getenv("RC_ANALYSE_LOG"),"a");
    if (f) { fputc('0'+TEST_ID,f); fputc(c,f); fclose(f); }
}

void GetGlobalInfoW(struct GlobalInfo *g) {
    g->Guid.Data1=TEST_ID;
    g->Title=L"Probe";
    g->Author=L"Test";
    g->Description=L"Archive analysis lifecycle";
}
HANDLE AnalyseW(const struct AnalyseInfo *i) {
    if (i->StructSize != sizeof(*i) || i->BufferSize != 6 || memcmp(i->Buffer,"sample",6)) return NULL;
    event('a'); return malloc(1);
}
void CloseAnalyseW(const struct CloseAnalyseInfo *i) {event('c'); free(i->Handle);}
HANDLE OpenW(const struct OpenInfo *i) {
    struct OpenAnalyseInfo *a=(struct OpenAnalyseInfo*)i->Data;
    if (i->OpenFrom!=OPEN_ANALYSE || !a || !a->Info || a->Info->BufferSize!=6) return NULL;
    event('o'); return a->Handle;
}
intptr_t GetFindDataW(struct GetFindDataInfo *i) {
    static struct PluginPanelItem entry;
    entry.FileName=L"in plugin";
    i->PanelItem=&entry; i->ItemsNumber=1; return 1;
}
void ClosePanelW(const struct ClosePanelInfo *i) {event('p'); free(i->hPanel);}
