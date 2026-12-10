// Linux browse/extract path of ArcLite's AnalyseW and OPEN_ANALYSE workflow.
#include "../archive/panel.hpp"
#include <cstring>
namespace linux_archive {
static bool matches(const AnalyseInfo& info) {
    const auto *p=static_cast<const unsigned char*>(info.Buffer);
    if (info.BufferSize>=6 && !memcmp(p,"7z\xBC\xAF\x27\x1C",6)) return true;
    return info.BufferSize>=4 && p[0]=='P' && p[1]=='K'
        && ((p[2]==3 && p[3]==4) || (p[2]==5 && p[3]==6));
}
const Format& format() {
    static const Format f{{0x65642111,0xaa69,0x4b84,{0xb4,0xb8,0x92,0x49,0x57,0x9e,0xc4,0xfa}},
        L"ArcLite",L"ZIP and 7z archive panel",357,matches,[](archive *r){
            archive_read_support_format_zip(r); archive_read_support_format_7zip(r);
        }, true};
    return f;
}
}

#include "update.hpp"
using linux_archive::last_error;
intptr_t WINAPI PutFilesW(const PutFilesInfo *info) {
    try {
        last_error.clear();
        if (!info || !info->hPanel) return 0;
        arclite_update::update(*static_cast<linux_archive::Panel*>(info->hPanel), *info);
        return 1;
    } catch (const std::exception& e) {
        try { last_error = linux_archive::wide(e.what()); } catch (...) {}
    } catch (...) {}
    return 0;
}
