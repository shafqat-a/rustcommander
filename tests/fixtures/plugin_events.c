#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>
#include <plugin.hpp>

static struct PluginStartupInfo startup;

void GetGlobalInfoW(struct GlobalInfo *g) {
    g->Guid.Data1 = 91;
    g->Title = L"Events";
    g->Description = L"Records callback order";
    g->Author = L"Test";
}
void SetStartupInfoW(const struct PluginStartupInfo *info) { startup = *info; }

static int is_sample(wchar_t *buf, intptr_t len) {
    return len >= 7 && wcscmp(buf + len - 7, L"sample") == 0;
}
static void record(char kind, intptr_t event, intptr_t id) {
    FILE *log = fopen(getenv("RC_EVENT_LOG"), "a");
    if (log) { fprintf(log, "%c %ld %ld\n", kind, (long)event, (long)id); fclose(log); }
}
intptr_t ProcessViewerEventW(const struct ProcessViewerEventInfo *e) {
    struct ViewerInfo v = {.StructSize = sizeof(v)};
    if (!startup.ViewerControl || !startup.ViewerControl(e->ViewerID, VCTL_GETINFO, 0, &v)
        || v.ViewerID != e->ViewerID || v.FileSize != 6 || v.WindowSizeX <= 0) return 0;
    intptr_t n = startup.ViewerControl(e->ViewerID, VCTL_GETFILENAME, 0, NULL);
    wchar_t *buf = calloc(n, sizeof(*buf));
    if (buf && startup.ViewerControl(e->ViewerID, VCTL_GETFILENAME, n, buf) == n && is_sample(buf,n))
        record('v', e->Event, e->ViewerID);
    free(buf);
    return 1;
}
intptr_t ProcessEditorInputW(const struct ProcessEditorInputInfo *input) {
    return input->StructSize == sizeof(*input) && input->Rec.EventType == 1
        && input->Rec.Event.KeyEvent.bKeyDown && input->Rec.Event.KeyEvent.uChar.UnicodeChar == 'z';
}
intptr_t ProcessEditorEventW(const struct ProcessEditorEventInfo *e) {
    if (e->Event == EE_SAVE) {
        const struct EditorSaveFile *s = e->Param;
        if (!s || s->StructSize != sizeof(*s) || !s->FileName || !s->FileEOL || !s->CodePage) return 0;
    }
    struct EditorInfo i = {.StructSize = sizeof(i)};
    if (!startup.EditorControl || !startup.EditorControl(e->EditorID, ECTL_GETINFO, 0, &i)
        || i.EditorID != e->EditorID || i.TotalLines != 1 || !i.CodePage) return 0;
    intptr_t n = startup.EditorControl(e->EditorID, ECTL_GETFILENAME, 0, NULL);
    wchar_t *buf = calloc(n, sizeof(*buf));
    if (buf && startup.EditorControl(e->EditorID, ECTL_GETFILENAME, n, buf) == n && is_sample(buf,n))
        record('e', e->Event, e->EditorID);
    free(buf);
    return 1;
}
intptr_t ProcessDialogEventW(const struct ProcessDialogEventInfo *e) {
    if (e->StructSize != sizeof(*e) || e->Param->StructSize != sizeof(*e->Param)) return 0;
    if (e->Param->Msg == DN_CLOSE && e->Event == DE_DLGPROCINIT) {
        static int vetoed;
        record('d', e->Param->Param1, (intptr_t)e->Param->hDlg);
        if (!vetoed++) { e->Param->Result = 0; return 1; }
    }
    return 0;
}
