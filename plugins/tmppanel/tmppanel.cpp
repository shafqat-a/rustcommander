// Linux port of the common list and panel callbacks in TmpPanel.cpp and TmpClass.cpp.
#include <panel.hpp>
#include <initguid.h>
#include <guid.hpp>
#include <version.hpp>
#include <TmpLng.hpp>
#include <algorithm>
#include <array>
#include <fstream>
#include <memory>
#include <sys/stat.h>

namespace {
namespace fs = std::filesystem;
PluginStartupInfo startup{};
using Items = std::vector<std::string>;
std::array<Items, 10> common_lists;
struct Panel {
    size_t index = 0;
};
const wchar_t *msg(int id) { return startup.GetMsg(&MainGuid, id); }

bool append(Items &files, const fs::path &path) {
    std::error_code error;
    auto full = fs::absolute(path, error).lexically_normal();
    if (error || !fs::exists(full, error))
        return false;
    if (std::find(files.begin(), files.end(), full.native()) == files.end())
        files.push_back(full.native());
    return true;
}
void unquote(std::string &text) {
    if (text.size() >= 2 && text.front() == '"' && text.back() == '"')
        text = text.substr(1, text.size() - 2);
}
bool load_list(Items &files, const fs::path &file) {
    std::ifstream input(file);
    if (!input)
        return false;
    Items next;
    std::string line;
    while (std::getline(input, line)) {
        if (!line.empty() && line.back() == '\r')
            line.pop_back();
        if (line.compare(0, 3, "\xef\xbb\xbf") == 0)
            line.erase(0, 3);
        unquote(line);
        if (!line.empty())
            append(next, file.parent_path() / fs::path(line));
    }
    if (input.bad())
        return false;
    files.swap(next);
    return true;
}
} // namespace
void WINAPI GetGlobalInfoW(GlobalInfo *g) {
    g->StructSize = sizeof(*g);
    g->MinFarVersion = FARMANAGERVERSION;
    g->Version = PLUGIN_VERSION;
    g->Guid = MainGuid;
    g->Title = PLUGIN_NAME;
    g->Description = PLUGIN_DESC;
    g->Author = PLUGIN_AUTHOR;
}
void WINAPI SetStartupInfoW(const PluginStartupInfo *info) { startup = *info; }
void WINAPI GetPluginInfoW(PluginInfo *info) {
    static const wchar_t *label;
    label = msg(MTempPanel);
    linux_panel::menus(info, MenuGuid, &label, L"tmp");
    info->Flags = PF_PRELOAD;
}
HANDLE WINAPI OpenW(const OpenInfo *info) {
    try {
        auto panel = std::make_unique<Panel>();
        if (info->OpenFrom == OPEN_COMMANDLINE) {
            const auto *data = reinterpret_cast<const OpenCommandLineInfo *>(info->Data);
            std::string arg = linux_panel::utf8(data->CommandLine);
            arg.erase(0, arg.find_first_not_of(" \t"));
            if (arg.size() >= 2 && arg[0] == '+' && arg[1] >= '0' && arg[1] <= '9' &&
                (arg.size() == 2 || arg[2] == ' ')) {
                panel->index = arg[1] - '0';
                arg.erase(0, 2);
                arg.erase(0, arg.find_first_not_of(" \t"));
            }
            unquote(arg);
            if (!arg.empty() && !load_list(common_lists[panel->index], arg))
                return nullptr;
        }
        return panel.release();
    } catch (...) {
        return nullptr;
    }
}
void WINAPI ClosePanelW(const ClosePanelInfo *info) { delete static_cast<Panel *>(info->hPanel); }
void WINAPI GetOpenPanelInfoW(OpenPanelInfo *info) {
    info->Flags = OPIF_ADDDOTS | OPIF_SHOWNAMESONLY | OPIF_REALNAMES;
    info->PanelTitle = msg(MTempPanel);
    info->Format = L"Temporary panel";
    info->CurDir = L"";
}
intptr_t WINAPI GetFindDataW(GetFindDataInfo *info) {
    const auto &files = common_lists[static_cast<Panel *>(info->hPanel)->index];
    PluginPanelItem *rows = nullptr;
    try {
        rows = new PluginPanelItem[files.size()]{};
        for (size_t i = 0; i < files.size(); ++i) {
            const auto &name = files[i];
            rows[i].FileName = linux_panel::copy(linux_panel::wide(name));
            struct stat statbuf{};
            if (::stat(name.c_str(), &statbuf) == 0) {
                rows[i].FileSize = statbuf.st_size;
                rows[i].AllocationSize = statbuf.st_blocks * 512;
                rows[i].FileAttributes = S_ISDIR(statbuf.st_mode) ? 16 : 32;
                rows[i].NumberOfLinks = statbuf.st_nlink;
            }
        }
    } catch (...) {
        if (rows)
            linux_panel::free_items(rows, files.size());
        return 0;
    }
    info->PanelItem = rows;
    info->ItemsNumber = files.size();
    return 1;
}
void WINAPI FreeFindDataW(const FreeFindDataInfo *info) {
    linux_panel::free_items(info->PanelItem, info->ItemsNumber);
}
intptr_t WINAPI PutFilesW(const PutFilesInfo *info) {
    if (info->Move)
        return 0;
    try {
        auto &list = common_lists[static_cast<Panel *>(info->hPanel)->index];
        auto next = list;
        const fs::path dir = linux_panel::utf8(info->SrcPath);
        for (size_t i = 0; i < info->ItemsNumber; ++i)
            if (!append(next, dir / fs::path(linux_panel::utf8(info->PanelItem[i].FileName))))
                return 0;
        list.swap(next);
        return 1;
    } catch (...) {
        return 0;
    }
}
intptr_t WINAPI DeleteFilesW(const DeleteFilesInfo *info) {
    try {
        auto &files = common_lists[static_cast<Panel *>(info->hPanel)->index];
        for (size_t i = 0; i < info->ItemsNumber; ++i) {
            auto name = linux_panel::utf8(info->PanelItem[i].FileName);
            files.erase(std::remove(files.begin(), files.end(), name), files.end());
        }
        return 1;
    } catch (...) {
        return 0;
    }
}
intptr_t WINAPI GetFilesW(GetFilesInfo *info) {
    if (info->Move)
        return 0;
    try {
        const auto directory = fs::path(linux_panel::utf8(info->DestPath));
        for (size_t i = 0; i < info->ItemsNumber; ++i) {
            const fs::path file = linux_panel::utf8(info->PanelItem[i].FileName);
            if (!fs::is_regular_file(file) || !fs::copy_file(file, directory / file.filename()))
                return 0;
        }
        return 1;
    } catch (...) {
        return 0;
    }
}

intptr_t WINAPI ProcessPanelInputW(const ProcessPanelInputInfo *info) {
    const auto &key = info->Rec.Event.KeyEvent;
    if (info->Rec.EventType != 1 || !key.bKeyDown)
        return 0;
    auto panel = static_cast<Panel *>(info->hPanel);
    const auto mods = key.dwControlKeyState & 31;
    if ((mods & 3) && (mods & 16) && !(mods & 12) && key.wVirtualKeyCode >= '0' &&
        key.wVirtualKeyCode <= '9') {
        panel->index = key.wVirtualKeyCode - '0';
    } else if (mods == 0 && key.wVirtualKeyCode == 0x76) {
        // TmpPanel::ProcessRemoveKey iterates the host's selection in current view order.
        try {
            PanelInfo screen{};
            screen.StructSize = sizeof(screen);
            if (!startup.PanelControl(panel, FCTL_GETPANELINFO, 0, &screen))
                return 0;
            std::vector<std::string> removed;
            for (size_t i = 0; i < screen.SelectedItemsNumber; ++i) {
                auto bytes = startup.PanelControl(panel, FCTL_GETSELECTEDPANELITEM, i, nullptr);
                if (bytes <= 0)
                    return 1;
                auto mem = std::make_unique<unsigned char[]>(bytes);
                FarGetPluginPanelItem request{sizeof(request), size_t(bytes),
                                              reinterpret_cast<PluginPanelItem *>(mem.get())};
                if (!startup.PanelControl(panel, FCTL_GETSELECTEDPANELITEM, i, &request))
                    return 1;
                removed.push_back(linux_panel::utf8(request.Item->FileName));
            }
            auto &files = common_lists[panel->index];
            for (auto &name : removed)
                files.erase(std::remove(files.begin(), files.end(), name), files.end());
        } catch (...) {
            return 1;
        }
    } else {
        return 0;
    }
    startup.PanelControl(panel, FCTL_UPDATEPANEL, 0, nullptr);
    startup.PanelControl(panel, FCTL_REDRAWPANEL, 0, nullptr);
    return 1;
}
