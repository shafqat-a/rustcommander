#pragma once
#include <array>
#include <cstring>
#include <cwchar>

namespace linux_archive {
static FARAPIINPUTBOX input_box;
static thread_local std::wstring last_error;

// The buffers belong to one read. libarchive frees its reader before these are wiped.
struct Password {
    std::array<wchar_t, 1024> wide{};
    std::array<char, 4096> bytes{};
    bool requested{}, cancelled{};
    ~Password() {
        explicit_bzero(wide.data(), sizeof(wide));
        explicit_bzero(bytes.data(), sizeof(bytes));
    }
    static const char *request(archive *, void *opaque) noexcept {
        auto& self = *static_cast<Password*>(opaque);
        if (self.requested || !input_box) return nullptr;
        self.requested = true;
        if (!input_box(nullptr, nullptr, L"Archive password", L"Password", nullptr, nullptr,
                       self.wide.data(), self.wide.size(), nullptr, FIB_PASSWORD)) {
            self.cancelled = true;
            return nullptr;
        }
        auto converter = iconv_open("UTF-8", "WCHAR_T");
        if (converter == reinterpret_cast<iconv_t>(-1)) return nullptr;
        char *src = reinterpret_cast<char*>(self.wide.data()), *dst = self.bytes.data();
        size_t in = wcsnlen(self.wide.data(), self.wide.size()) * sizeof(wchar_t), out = self.bytes.size()-1;
        auto result = iconv(converter, &src, &in, &dst, &out);
        iconv_close(converter);
        explicit_bzero(self.wide.data(), sizeof(self.wide));
        return result == size_t(-1) ? nullptr : self.bytes.data();
    }
};
} // namespace linux_archive
