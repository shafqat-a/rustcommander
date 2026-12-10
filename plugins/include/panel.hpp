// Common Linux representations used by the bundled Far panels.
#pragma once
#include <plugin.hpp>
#include <iconv.h>
#include <stdexcept>
#include <algorithm>
#include <filesystem>

#include <string>
#include <vector>

namespace linux_panel {
template <typename To, typename From>
std::basic_string<To> convert(const std::basic_string<From> &input, const char *from,
                              const char *to) {
    std::basic_string<To> output(input.size() * 4 + 1, To{});
    auto converter = iconv_open(to, from);
    if (converter == reinterpret_cast<iconv_t>(-1))
        throw std::runtime_error("encoding unavailable");
    char *source = reinterpret_cast<char *>(const_cast<From *>(input.data()));
    char *destination = reinterpret_cast<char *>(output.data());
    size_t in_bytes = input.size() * sizeof(From), out_bytes = output.size() * sizeof(To);
    auto result = iconv(converter, &source, &in_bytes, &destination, &out_bytes);
    iconv_close(converter);
    if (result == static_cast<size_t>(-1))
        throw std::runtime_error("invalid encoded filename");
    output.resize(output.size() - out_bytes / sizeof(To));
    return output;
}
inline std::wstring wide(const std::string &s) { return convert<wchar_t>(s, "UTF-8", "WCHAR_T"); }
inline std::string utf8(const std::wstring &s) { return convert<char>(s, "WCHAR_T", "UTF-8"); }
inline wchar_t *copy(const std::wstring &text) {
    auto *result = new wchar_t[text.size() + 1];
    std::copy(text.begin(), text.end(), result);
    result[text.size()] = 0;
    return result;
}
inline void free_items(PluginPanelItem *items, size_t count) {
    for (size_t i = 0; i < count; ++i) {
        delete[] items[i].FileName;
        delete[] items[i].Description;
    }
    delete[] items;
}
inline void menus(PluginInfo *info, const GUID &menu, const wchar_t *const *label,
                  const wchar_t *prefix) {
    info->StructSize = sizeof(*info);
    info->PluginMenu = {&menu, label, 1};
    info->DiskMenu = info->PluginMenu;
    info->CommandPrefix = prefix;
}
} // namespace linux_panel
