// Linux implementation of ProcList's local process listing and confirmed removal.
#include <panel.hpp>
#include <initguid.h>
#include <guid.hpp>
#include <version.hpp>
#include <Proclng.hpp>
#include <charconv>
#include <csignal>
#include <fstream>
#include <memory>
#include <sstream>
#include <sys/syscall.h>
#include <unistd.h>

namespace {
PluginStartupInfo startup{};
struct Process {
    pid_t pid;
    unsigned long long started;
    std::string name;
};
struct Panel {};
const wchar_t *msg(int i) { return startup.GetMsg(&MainGuid, i); }

// /proc/PID/stat starts with a parenthesized comm which may itself contain ')'
// or a newline. The last ')' precedes the state and remaining numeric fields.
bool read_process(pid_t pid, Process &process) {
    std::ifstream file("/proc/" + std::to_string(pid) + "/stat");
    std::string stat((std::istreambuf_iterator<char>(file)), {});
    auto first = stat.find('('), last = stat.rfind(')');
    if (first == std::string::npos || last <= first)
        return false;
    std::istringstream fields(stat.substr(last + 1));
    std::string ignored;
    for (int index = 3; index < 22; ++index)
        if (!(fields >> ignored))
            return false;
    process.pid = pid;
    process.name = stat.substr(first + 1, last - first - 1);
    return static_cast<bool>(fields >> process.started);
}
void release_process(void *p, const FarPanelItemFreeInfo *) { delete static_cast<Process *>(p); }

bool stop(const Process &target) {
    // A pidfd binds signal delivery to this process even if the original
    // exits and Linux reuses its numeric PID while confirmation is displayed.
    int fd = static_cast<int>(syscall(SYS_pidfd_open, target.pid, 0));
    if (fd < 0)
        return false;
    bool sent = false;
    try {
        Process now{};
        if (read_process(target.pid, now) && now.started == target.started)
            sent = syscall(SYS_pidfd_send_signal, fd, SIGTERM, nullptr, 0) == 0;
    } catch (...) {
        close(fd);
        throw;
    }
    close(fd);
    return sent;
}
std::wstring format(int id, const std::wstring &value) {
    std::wstring text = msg(id);
    auto at = text.find(L"{0}");
    if (at != std::wstring::npos)
        text.replace(at, 3, value);
    return text;
}
bool confirm(const std::wstring &question, bool warning) {
    const wchar_t *items[] = {msg(MDeleteTitle), question.c_str(), msg(MDeleteDelete),
                              msg(MCancel)};
    return startup.Message && startup.Message(&MainGuid, nullptr, warning ? FMSG_WARNING : 0,
                                              nullptr, items, 4, 2) == 0;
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
    label = msg(MPlistPanel);
    linux_panel::menus(info, MenuGuid, &label, L"plist");
}
HANDLE WINAPI OpenW(const OpenInfo *) { return new (std::nothrow) Panel; }
void WINAPI ClosePanelW(const ClosePanelInfo *info) { delete static_cast<Panel *>(info->hPanel); }
void WINAPI GetOpenPanelInfoW(OpenPanelInfo *info) {
    info->Flags = OPIF_ADDDOTS;
    info->PanelTitle = msg(MPlistPanel);
    info->CurDir = L"";
    info->Format = L"Process list";
}
intptr_t WINAPI GetFindDataW(GetFindDataInfo *info) {
    std::vector<std::unique_ptr<Process>> tasks;
    PluginPanelItem *rows = nullptr;
    try {
        for (const auto &entry : std::filesystem::directory_iterator("/proc")) {
            auto text = entry.path().filename().native();
            pid_t pid{};
            auto read = std::from_chars(text.data(), text.data() + text.size(), pid);
            if (read.ec != std::errc{} || read.ptr != text.data() + text.size() || pid <= 0)
                continue;
            auto task = std::make_unique<Process>();
            if (read_process(pid, *task))
                tasks.push_back(std::move(task));
        }
        rows = new PluginPanelItem[tasks.size()]{};
        for (size_t i = 0; i < tasks.size(); ++i) {
            std::wstring name;
            try {
                name = linux_panel::wide(tasks[i]->name);
            } catch (const std::runtime_error &) {
                name = L"?";
            }
            rows[i].FileName =
                linux_panel::copy(name + L" [" + std::to_wstring(tasks[i]->pid) + L"]");
            rows[i].UserData = {tasks[i].get(), release_process};
        }
        for (auto &task : tasks)
            task.release();
    } catch (...) {
        if (rows)
            linux_panel::free_items(rows, tasks.size());
        return 0;
    }
    info->PanelItem = rows;
    info->ItemsNumber = tasks.size();
    return 1;
}
void WINAPI FreeFindDataW(const FreeFindDataInfo *info) {
    linux_panel::free_items(info->PanelItem, info->ItemsNumber);
}
intptr_t WINAPI DeleteFilesW(const DeleteFilesInfo *info) {
    if (!info->ItemsNumber)
        return 0;
    try {
        std::wstring question = info->ItemsNumber == 1
                                    ? format(MDeleteProcess, info->PanelItem[0].FileName)
                                    : msg(MDeleteProcesses);
        if (!confirm(question, false))
            return 0;
        if (info->ItemsNumber > 1 &&
            !confirm(format(MDeleteNumberOfProcesses, std::to_wstring(info->ItemsNumber)), true))
            return 0;
        bool ok = true;
        for (size_t i = 0; i < info->ItemsNumber; ++i) {
            auto *task = static_cast<Process *>(info->PanelItem[i].UserData.Data);
            if (!task || !stop(*task)) {
                ok = false;
                auto text = format(MCannotDeleteProc, info->PanelItem[i].FileName);
                const wchar_t *items[] = {msg(MError), text.c_str(), msg(MOk)};
                startup.Message(&MainGuid, nullptr, FMSG_WARNING, nullptr, items, 3, 1);
            }
        }
        return ok;
    } catch (...) {
        return 0;
    }
}
