// Linux port of MultiArc's targz.cpp IsArchive and IsTarHeader detection.
#include "../archive/panel.hpp"
#include <cstring>
namespace linux_archive {
static bool matches(const AnalyseInfo& info) {
    const auto *p=static_cast<const unsigned char*>(info.Buffer);
    if (info.BufferSize>=2 && ((p[0]==0x1f && (p[1]==0x8b || p[1]==0x9d)) || (p[0]=='B' && p[1]=='Z'))) return true;
    if (info.BufferSize<512) return false;
    // TAR stores an octal checksum calculated with the checksum area as spaces.
    uint64_t expected=0, sum=256;
    for (size_t i=148;i<156 && p[i]>='0' && p[i]<='7';++i) expected=8*expected+p[i]-'0';
    for (size_t i=0;i<512;++i) if (i<148 || i>=156) sum+=p[i];
    if (sum==expected) return true;
    // An empty tar has two consecutive zero blocks and no file headers.
    const std::wstring name(info.FileName);
    return name.size()>=4 && name.substr(name.size()-4)==L".tar" && info.BufferSize>=1024
        && std::all_of(p,p+1024,[](unsigned char c){return c==0;});
}
const Format& format() {
    static const Format f{{0xc5508ddb,0x5175,0x4736,{0x9a,0x10,0xc8,0xf6,0xee,0xd7,0xb3,0x2f}},
        L"MultiArc",L"TAR and compressed TAR archive panel",200,matches,[](archive *r){
            archive_read_support_format_tar(r);
            archive_read_support_filter_gzip(r); archive_read_support_filter_bzip2(r); archive_read_support_filter_compress(r);
        }};
    return f;
}
}
