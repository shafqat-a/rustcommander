// Update a private copy, then publish the verified ZIP with one same-directory rename.
#pragma once
#include <zip.h>
#include <dirent.h>
#include <sys/file.h>
#include <sys/xattr.h>
#include <array>
#include <cstdio>
#include <system_error>

namespace arclite_update {
namespace fs = std::filesystem;
using linux_archive::Panel;
using linux_archive::utf8;
using linux_archive::wide;

inline void require(bool good, const char *why) {
    if (!good) throw std::runtime_error(why);
}
inline void check_zip(bool good, zip_t *zip) {
    if (!good) throw std::runtime_error(zip_strerror(zip));
}
inline int checked(int result, const char *operation) {
    if (result < 0) throw std::system_error(errno, std::generic_category(), operation);
    return result;
}
struct Fd {
    int value;
    explicit Fd(int fd): value(checked(fd, "Opening archive or source")) {}
    Fd(const Fd&) = delete;
    ~Fd() { close(value); }
    struct stat status() const {
        struct stat result{};
        checked(fstat(value, &result), "Checking file");
        return result;
    }
};
struct WorkDir {
    fs::path path;
    explicit WorkDir(int parent) {
        auto name = "/proc/self/fd/" + std::to_string(parent) + "/.rc-zip-XXXXXX";
        if (!mkdtemp(name.data())) throw std::system_error(errno, std::generic_category(), "Creating ZIP work directory");
        path = name;
    }
    ~WorkDir() {
        std::error_code error;
        fs::remove_all(path, error);
    }
};
inline void copy_archive(int from, int to) {
    std::array<char, 65536> buffer;
    for (;;) {
        auto count = read(from, buffer.data(), buffer.size());
        if (count < 0 && errno == EINTR) continue;
        checked(count, "Reading original archive");
        if (!count) return;
        for (ssize_t pos = 0; pos < count;) {
            auto written = write(to, buffer.data() + pos, count - pos);
            if (written < 0 && errno == EINTR) continue;
            require(checked(written, "Staging archive") > 0, "Archive staging made no progress");
            pos += written;
        }
    }
}

inline bool valid_component(const std::string& name) {
    return !name.empty() && name != "." && name != ".." && name.find_first_of("/\\") == name.npos
        && !(name.size() > 1 && name[1] == ':');
}

struct Member {
    bool directory;
    zip_int64_t index;
};
class Members {
    zip_t *zip;
    std::map<std::string, Member> names;
    struct stat archive, parent;
    // libzip reads its file sources on zip_close. Retain identities to detect edits during that read.
    struct Input { std::unique_ptr<Fd> fd; struct stat version; };
    std::vector<Input> inputs;

    void register_path(const std::string& name, bool directory, zip_int64_t index) {
        size_t start = 0;
        for (;;) {
            const auto end = name.find('/', start);
            require(valid_component(name.substr(start, end - start)), "ZIP contains a non-canonical member path");
            bool leaf = end == name.npos;
            Member member{!leaf || directory, leaf ? index : -1};
            auto [it, inserted] = names.emplace(name.substr(0, end), member);
            if (!inserted) {
                require(it->second.directory == member.directory, "ZIP file and directory names conflict");
                if (leaf) {
                    require(it->second.index == -1, "Duplicate ZIP member");
                    it->second.index = index;
                }
            }
            if (leaf) break;
            start = end + 1;
        }
    }
public:
    Members(zip_t *zip, struct stat archive, struct stat parent): zip(zip), archive(archive), parent(parent) {
        auto count = zip_get_num_entries(zip, 0);
        require(count >= 0, "Cannot read ZIP central directory");
        for (zip_uint64_t i = 0; i < static_cast<zip_uint64_t>(count); ++i) {
            zip_stat_t stat{};
            require(zip_stat_index(zip, i, 0, &stat) == 0 && stat.name, "Cannot inspect ZIP member");
            require((stat.valid & ZIP_STAT_ENCRYPTION_METHOD) && stat.encryption_method == ZIP_EM_NONE,
                    "Encrypted ZIP updates require a password and are unavailable");
            std::string name(stat.name);
            const bool dir = !name.empty() && name.back() == '/';
            if (dir) name.pop_back();
            zip_uint8_t os;
            zip_uint32_t attrs;
            require(zip_file_get_external_attributes(zip, i, 0, &os, &attrs) == 0, "Cannot inspect ZIP attributes");
            const auto type = (attrs >> 16) & S_IFMT;
            require(os != ZIP_OPSYS_UNIX || !type || type == (dir ? S_IFDIR : S_IFREG),
                    "Updating ZIP archives with special files is unavailable");
            register_path(name, dir, i);
        }
    }

    void add(int source_dir, const std::string& base, const std::string& prefix, bool editing) {
        require(valid_component(base), "Invalid ZIP source name");
        const auto name = prefix.empty() ? base : prefix + "/" + base;
        auto fd = std::make_unique<Fd>(openat(source_dir, base.c_str(), O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC));
        const auto st = fd->status();
        require(!(st.st_dev == archive.st_dev && st.st_ino == archive.st_ino), "Cannot add the archive to itself");
        auto found = names.find(name);
        const bool directory = S_ISDIR(st.st_mode);
        require(directory || S_ISREG(st.st_mode), "ZIP input must be a regular file or directory");
        require(found == names.end() || found->second.directory == directory, "ZIP file and directory names conflict");
        require(!editing || (found != names.end() && !directory), "Edited ZIP member no longer exists");
        if (directory) {
            require(!(st.st_dev == parent.st_dev && st.st_ino == parent.st_ino), "Cannot add a directory containing the archive");
            if (found == names.end()) {
                const auto i = zip_dir_add(zip, name.c_str(), ZIP_FL_ENC_UTF_8);
                check_zip(i >= 0, zip);
                register_path(name, true, i);
            }
            int directory_fd = checked(dup(fd->value), "Opening source directory");
            auto raw = fdopendir(directory_fd);
            if (!raw) { close(directory_fd); throw std::runtime_error("Could not read ZIP source directory"); }
            std::unique_ptr<DIR, int(*)(DIR*)> dir(raw, closedir);
            for (;;) {
                errno = 0;
                auto entry = readdir(dir.get());
                if (!entry) {
                    checked(errno ? -1 : 0, "Reading source directory");
                    break;
                }
                std::string child(entry->d_name);
                if (child != "." && child != "..") add(fd->value, child, name, false);
            }
        } else {
            int stream_fd = checked(dup(fd->value), "Opening ZIP source");
            FILE *stream = fdopen(stream_fd, "rb");
            if (!stream) { close(stream_fd); throw std::runtime_error("Cannot open ZIP source stream"); }
            auto source = zip_source_filep(zip, stream, 0, 0);
            if (!source) { fclose(stream); throw std::runtime_error(zip_strerror(zip)); }
            const auto index = found == names.end()
                ? zip_file_add(zip, name.c_str(), source, ZIP_FL_ENC_UTF_8)
                : zip_file_replace(zip, found->second.index, source, 0);
            if (index < 0) { zip_source_free(source); throw std::runtime_error(zip_strerror(zip)); }
            const auto id = found == names.end() ? index : found->second.index;
            if (found == names.end()) {
                register_path(name, false, id);
                check_zip(zip_file_set_external_attributes(zip, id, 0, ZIP_OPSYS_UNIX,
                        static_cast<zip_uint32_t>(S_IFREG | (st.st_mode & 0777)) << 16) == 0, zip);
            }
            check_zip(zip_file_set_mtime(zip, id, st.st_mtime, 0) == 0, zip);
        }
        inputs.push_back({std::move(fd), st});
    }
    void check_sources() const {
        for (const auto& input : inputs)
            require(linux_archive::same_file_version(input.version, input.fd->status()), "Input changed during ZIP update");
    }
};

inline void copy_metadata(const Fd& original, const Fd& output) {
    auto st = original.status();
    auto dest = output.status();
    if (dest.st_uid != st.st_uid || dest.st_gid != st.st_gid)
        checked(fchown(output.value, st.st_uid, st.st_gid), "Preserving archive ownership");
    checked(fchmod(output.value, st.st_mode & 0777), "Preserving archive permissions");
    auto length = flistxattr(original.value, nullptr, 0);
    if (length < 0 && errno == ENOTSUP) return;
    checked(length, "Reading archive attributes");
    std::vector<char> keys(length);
    if (!length) return;
    length = checked(flistxattr(original.value, keys.data(), keys.size()), "Reading archive attributes");
    for (ssize_t i = 0; i < length;) {
        const char *key = keys.data() + i;
        i += std::strlen(key) + 1;
        // Never copy a file capability to rewritten content.
        if (!std::strcmp(key, "security.capability")) continue;
        auto size = checked(fgetxattr(original.value, key, nullptr, 0), "Reading archive attribute");
        std::vector<char> value(size);
        checked(fgetxattr(original.value, key, value.data(), value.size()), "Reading archive attribute");
        checked(fsetxattr(output.value, key, value.data(), value.size(), 0), "Preserving archive attribute");
    }
}

inline void update(Panel& panel, const PutFilesInfo& info) {
    require(!info.Move && info.ItemsNumber && info.SrcPath && info.PanelItem, "Invalid ZIP update request");
    auto path = fs::absolute(utf8(panel.path));
    Fd parent(open(path.parent_path().c_str(), O_RDONLY|O_DIRECTORY|O_CLOEXEC));
    checked(flock(parent.value, LOCK_EX|LOCK_NB), "Another archive update is in progress");
    Fd original(openat(parent.value, path.filename().c_str(), O_RDWR|O_NOFOLLOW|O_CLOEXEC|O_NONBLOCK));
    const auto st = original.status();
    require(S_ISREG(st.st_mode) && st.st_nlink == 1, "Updating linked or special archive files is unavailable");
    require(linux_archive::same_file_version(st, panel.version), "Archive changed since opening; reopen it before updating");
    unsigned char signature[4]{};
    require(pread(original.value, signature, 4, 0) == 4 && signature[0] == 'P' && signature[1] == 'K'
        && ((signature[2] == 3 && signature[3] == 4) || (signature[2] == 5 && signature[3] == 6)),
        "This archive format is read-only; updates are available for ZIP");
    WorkDir work(parent.value);
    const auto candidate = work.path / "archive";
    {
        Fd copy(open(candidate.c_str(), O_WRONLY|O_CREAT|O_EXCL|O_CLOEXEC, 0600));
        copy_archive(original.value, copy.value);
    }
    std::unique_ptr<zip_t, decltype(&zip_discard)> zip(zip_open(candidate.c_str(), ZIP_CHECKCONS, nullptr), zip_discard);
    require(zip != nullptr, "Invalid or unsupported ZIP archive");
    Members members(zip.get(), st, parent.status());
    Fd source(open(utf8(info.SrcPath).c_str(), O_RDONLY|O_DIRECTORY|O_CLOEXEC));
    for (size_t i = 0; i < info.ItemsNumber; ++i) {
        require(info.PanelItem[i].FileName, "Missing ZIP source name");
        members.add(source.value, utf8(info.PanelItem[i].FileName), utf8(panel.directory), (info.OpMode & OPM_EDIT) != 0);
    }
    if (zip_close(zip.get()) != 0) throw std::runtime_error(zip_strerror(zip.get()));
    zip.release();
    members.check_sources();
    Panel refreshed(wide(candidate.string()).c_str());
    require(refreshed.load(), "Rebuilt ZIP cannot be opened");
    Fd output(open(candidate.c_str(), O_RDONLY|O_CLOEXEC));
    copy_metadata(original, output);
    checked(fsync(output.value), "Flushing rebuilt ZIP");
    struct stat latest{};
    checked(fstatat(parent.value, path.filename().c_str(), &latest, AT_SYMLINK_NOFOLLOW), "Checking original archive");
    require(linux_archive::same_file_version(st, latest), "Archive changed during ZIP update");
    checked(renameat(AT_FDCWD, candidate.c_str(), parent.value, path.filename().c_str()), "Publishing rebuilt ZIP");
    panel.nodes.swap(refreshed.nodes);
    panel.version = output.status();
    checked(fsync(parent.value), "Saving ZIP directory entry");
}
} // namespace arclite_update
