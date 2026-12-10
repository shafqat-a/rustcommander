// Linux runtime ABI used by both archive modules. Distribution development
// packages supply these declarations in archive.h and archive_entry.h.
#pragma once
#if __has_include(<archive.h>) && __has_include(<archive_entry.h>)
#include <archive.h>
#include <archive_entry.h>
#else
#include <cstddef>
#include <cstdint>
#include <sys/types.h>
extern "C" {
struct archive;
struct archive_entry;
archive *archive_read_new();
typedef const char *archive_passphrase_callback(archive *, void *);
int archive_read_set_passphrase_callback(archive *, void *, archive_passphrase_callback *);
int archive_read_free(archive *);
int archive_read_support_format_zip(archive *);
int archive_read_support_format_7zip(archive *);
int archive_read_support_format_tar(archive *);
int archive_read_support_filter_gzip(archive *);
int archive_read_support_filter_bzip2(archive *);
int archive_read_support_filter_compress(archive *);
int archive_read_open_filename(archive *, const char *, size_t);
int archive_read_next_header(archive *, archive_entry **);
const char *archive_entry_pathname(archive_entry *);
const char *archive_entry_hardlink(archive_entry *);
mode_t archive_entry_filetype(archive_entry *);
int64_t archive_entry_size(archive_entry *);
time_t archive_entry_mtime(archive_entry *);
int archive_read_data_into_fd(archive *, int);
}
#define ARCHIVE_OK 0
#define ARCHIVE_EOF 1
#endif
