// Common Linux implementation of Far's read-only archive panel operations.
// Each module registers its own format readers and identifies candidate headers.
#pragma once
#include "../include/panel.hpp"
#include "libarchive.hpp"
#include "password.hpp"
#include <algorithm>
#include <filesystem>
#include <cwchar>
#include <fcntl.h>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <sys/stat.h>
#include <unistd.h>
#include <vector>

namespace linux_archive {
using Reader = std::unique_ptr<archive, decltype(&archive_read_free)>;

struct Format {
    GUID guid;
    const wchar_t *name;
    const wchar_t *description;
    unsigned build;
    bool (*matches)(const AnalyseInfo&);
    void (*enable)(archive*);
    bool interactive_passwords = false;
};

const Format& format();

using linux_panel::utf8;
using linux_panel::wide;

struct Node {
    bool directory;
    uint64_t size;
    FILETIME mtime;
    size_t index;
};

// Archive paths describe a virtual tree. Reject absolute paths, drive paths
// and parent traversal before they can become selectable panel entries.
inline std::optional<std::wstring> name_of(archive_entry *entry) {
    const auto *raw=archive_entry_pathname(entry);
    if (!raw) return {};
    std::wstring name;
    try { name=wide(raw); } catch(const std::runtime_error&) { return {}; }
    std::replace(name.begin(),name.end(),L'\\',L'/');
    if (name.empty() || name.front()==L'/' || (name.size()>1 && name[1]==L':')) return {};
    std::wstring clean;
    for (size_t start=0; start<name.size();) {
        auto end=name.find(L'/',start);
        auto part=name.substr(start,end-start);
        if (part==L"..") return {};
        if (!part.empty() && part!=L".") {
            if (!clean.empty()) clean+=L'/';
            clean+=part;
        }
        if (end==std::wstring::npos) break;
        start=end+1;
    }
    if (clean.empty()) return {};
    return clean;
}

inline Reader reader(const std::wstring& path, Password* password=nullptr) {
    Reader r(archive_read_new(),archive_read_free);
    if (r) {
        format().enable(r.get());
        if (password) archive_read_set_passphrase_callback(r.get(), password, Password::request);
        if (archive_read_open_filename(r.get(),utf8(path).c_str(),65536)!=ARCHIVE_OK) r.reset();
    }
    return r;
}

inline bool same_file_version(const struct stat& a, const struct stat& b) {
    return a.st_dev == b.st_dev && a.st_ino == b.st_ino && a.st_size == b.st_size
        && a.st_ctim.tv_sec == b.st_ctim.tv_sec && a.st_ctim.tv_nsec == b.st_ctim.tv_nsec;
}

struct Panel {
    std::wstring path, directory, title;
    std::map<std::wstring,Node> nodes;
    struct stat version{};

    explicit Panel(const wchar_t *file):path(file),title(std::wstring(format().name)+L": "+file) {}

    bool load() {
        const auto file = utf8(path);
        if (stat(file.c_str(), &version) != 0) return false;
        auto r=reader(path);
        if (!r) return false;
        size_t index=0;
        archive_entry *entry;
        int status;
        while ((status=archive_read_next_header(r.get(),&entry))==ARCHIVE_OK) {
            ++index;
            auto name=name_of(entry);
            const auto type=archive_entry_filetype(entry);
            if (!name || (type!=S_IFREG && type!=S_IFDIR) || archive_entry_hardlink(entry)) continue;
            for (size_t slash=name->find(L'/'); slash!=name->npos; slash=name->find(L'/',slash+1))
                nodes.insert_or_assign(name->substr(0,slash),Node{true,0,{},0});
            auto found=nodes.find(*name);
            if (found!=nodes.end() && found->second.directory && type!=S_IFDIR) continue;
            const int64_t seconds=archive_entry_mtime(entry);
            uint64_t ticks=0;
            if (seconds>=-11644473600LL && seconds<=INT64_MAX/10000000LL-11644473600LL)
                ticks=static_cast<uint64_t>(seconds+11644473600LL)*10000000ULL;
            FILETIME ft{static_cast<DWORD>(ticks),static_cast<DWORD>(ticks>>32)};
            nodes.insert_or_assign(*name,Node{type==S_IFDIR,static_cast<uint64_t>(std::max<int64_t>(0,archive_entry_size(entry))),ft,index});
        }
        struct stat now{};
        return status==ARCHIVE_EOF && stat(file.c_str(), &now)==0 && same_file_version(version, now);
    }

    std::wstring child(std::wstring name) const {
        return directory.empty()?name:directory+L"/"+name;
    }

    bool extract(const std::wstring& base,const wchar_t *dest, OPERATION_MODES mode) const {
        if (base.empty() || base==L"." || base==L".." || base.find_first_of(L"/\\")!=base.npos) return false;
        const auto full=child(base);
        const auto it=nodes.find(full);
        if (it==nodes.end() || it->second.directory) return false;
        Password password;
        auto r=reader(path, format().interactive_passwords && !(mode & OPM_FIND) ? &password : nullptr);
        if (!r) return false;
        archive_entry *entry;
        for (size_t i=0;i<it->second.index;++i)
            if (archive_read_next_header(r.get(),&entry)!=ARCHIVE_OK) return false;
        if (name_of(entry)!=full || archive_entry_filetype(entry)!=S_IFREG || archive_entry_hardlink(entry)) return false;
        const auto output=utf8(std::wstring(dest)+L"/"+base);
        const int fd=open(output.c_str(),O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC,0600);
        if (fd<0) return false;
        const bool copied=archive_read_data_into_fd(r.get(),fd)==ARCHIVE_OK;
        const bool closed=close(fd)==0;
        if (!copied || !closed) {
            unlink(output.c_str());
            if (password.cancelled) last_error = L"Archive password entry cancelled.";
            else if (password.requested) last_error = L"Cannot decrypt the member. Check the archive password.";
            return false;
        }
        return true;
    }
};
}

void WINAPI SetStartupInfoW(const PluginStartupInfo *info) { linux_archive::input_box = info->InputBox; }
extern "C" const wchar_t* RustCommanderGetLastErrorW() { return linux_archive::last_error.c_str(); }

void WINAPI GetGlobalInfoW(GlobalInfo *info) {
    const auto& f=linux_archive::format();
    info->Guid=f.guid; info->Version=MAKEFARVERSION(3,0,0,f.build,VS_RELEASE);
    info->MinFarVersion=FARMANAGERVERSION;
    info->Title=f.name; info->Description=f.description; info->Author=L"Far Group, Linux port";
}
HANDLE WINAPI AnalyseW(const AnalyseInfo *info) {
    if (!info || !info->FileName || !linux_archive::format().matches(*info)) return nullptr;
    try {
        auto panel=std::make_unique<linux_archive::Panel>(info->FileName);
        return panel->load()?panel.release():nullptr;
    } catch (...) { return nullptr; }
}
void WINAPI CloseAnalyseW(const CloseAnalyseInfo *info) { delete static_cast<linux_archive::Panel*>(info->Handle); }
HANDLE WINAPI OpenW(const OpenInfo *info) {
    if (info->OpenFrom!=OPEN_ANALYSE || !info->Data) return nullptr;
    return reinterpret_cast<const OpenAnalyseInfo*>(info->Data)->Handle;
}
void WINAPI ClosePanelW(const ClosePanelInfo *info) { delete static_cast<linux_archive::Panel*>(info->hPanel); }
void WINAPI GetOpenPanelInfoW(OpenPanelInfo *info) {
    const auto& p=*static_cast<const linux_archive::Panel*>(info->hPanel);
    info->Flags=OPIF_ADDDOTS;
    info->HostFile=p.path.c_str(); info->CurDir=p.directory.c_str(); info->PanelTitle=p.title.c_str();
    info->Format=linux_archive::format().name;
}
intptr_t WINAPI SetDirectoryW(const SetDirectoryInfo *info) {
    try {
        auto& p=*static_cast<linux_archive::Panel*>(info->hPanel);
        if (!info->Dir) return 0;
        if (!wcscmp(info->Dir,L"..")) {
            const auto slash=p.directory.rfind(L'/');
            p.directory.resize(slash==p.directory.npos?0:slash);
        } else {
            auto next=p.child(info->Dir);
            auto it=p.nodes.find(next);
            if (it==p.nodes.end() || !it->second.directory) return 0;
            p.directory=std::move(next);
        }
        return 1;
    } catch (...) { return 0; }
}
intptr_t WINAPI GetFindDataW(GetFindDataInfo *info) {
    try {
        const auto& p=*static_cast<linux_archive::Panel*>(info->hPanel);
        const std::wstring prefix=p.directory.empty()?L"":p.directory+L"/";
        std::vector<PluginPanelItem> items;
        for (auto it=p.nodes.lower_bound(prefix);it!=p.nodes.end();++it) {
            const auto& [name,node]=*it;
            if (name.compare(0,prefix.size(),prefix)!=0) break;
            if (name.find(L'/',prefix.size())!=name.npos) continue;
            PluginPanelItem item{};
            item.FileName=name.c_str()+prefix.size();
            item.FileSize=node.size;
            item.FileAttributes=node.directory?0x10:0x20;
            item.LastWriteTime=node.mtime;
            items.push_back(item);
        }
        auto data=std::make_unique<PluginPanelItem[]>(items.size());
        std::copy(items.begin(),items.end(),data.get());
        info->PanelItem=data.release();
        info->ItemsNumber=items.size();
        return 1;
    } catch (...) {return 0;}
}
void WINAPI FreeFindDataW(const FreeFindDataInfo *info) { delete[] info->PanelItem; }
intptr_t WINAPI GetFilesW(GetFilesInfo *info) {
    try {
        linux_archive::last_error.clear();
        if (info->Move || info->ItemsNumber!=1 || !info->DestPath || !info->PanelItem->FileName) return 0;
        return static_cast<const linux_archive::Panel*>(info->hPanel)->extract(info->PanelItem->FileName,info->DestPath,info->OpMode);
    } catch (...) {return 0;}
}
