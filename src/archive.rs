//! Zip and tar listings. Far does this with plugins (`arclite`, `multiarc`); here it is built in
//! so a panel can walk an archive the same way it walks a directory.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::filemasks::is_archive_name;
use crate::platform::fs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zip,
    Tar,
    TarGz,
}

#[derive(Clone, Debug)]
pub struct Member {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

pub fn kind_of(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some(Kind::TarGz)
    } else if name.ends_with(".tar") {
        Some(Kind::Tar)
    } else if name.ends_with(".zip") {
        Some(Kind::Zip)
    } else if is_archive_name(&name) && name.ends_with(".zip") {
        Some(Kind::Zip)
    } else {
        None
    }
}

pub fn list(path: &Path, prefix: &str) -> io::Result<Vec<Member>> {
    let all = list_all(path)?;
    Ok(immediate_children(&all, prefix))
}

pub fn list_all(path: &Path) -> io::Result<Vec<Member>> {
    match kind_of(path) {
        Some(Kind::Zip) => list_zip(path),
        Some(Kind::Tar) => list_tar(path, false),
        Some(Kind::TarGz) => list_tar(path, true),
        None => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not an archive",
        )),
    }
}

fn immediate_children(all: &[Member], prefix: &str) -> Vec<Member> {
    let prefix = normalize_prefix(prefix);
    let mut dirs = std::collections::BTreeMap::<String, Member>::new();
    for member in all {
        let name = member.name.replace('\\', "/");
        let rest = if prefix.is_empty() {
            name.as_str()
        } else if let Some(rest) = name.strip_prefix(&prefix) {
            rest
        } else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        let rest = rest.trim_start_matches('/');
        if rest.is_empty() {
            continue;
        }
        if let Some((head, tail)) = rest.split_once('/') {
            dirs.entry(head.to_string()).or_insert(Member {
                name: head.to_string(),
                is_dir: true,
                size: 0,
            });
            let _ = tail;
        } else if member.is_dir || rest.ends_with('/') {
            dirs.entry(rest.trim_end_matches('/').to_string())
                .or_insert(Member {
                    name: rest.trim_end_matches('/').to_string(),
                    is_dir: true,
                    size: 0,
                });
        } else {
            dirs.insert(
                rest.to_string(),
                Member {
                    name: rest.to_string(),
                    is_dir: false,
                    size: member.size,
                },
            );
        }
    }
    dirs.into_values().collect()
}

fn normalize_prefix(prefix: &str) -> String {
    let p = prefix.replace('\\', "/");
    let p = p.trim_matches('/');
    if p.is_empty() {
        String::new()
    } else {
        format!("{p}/")
    }
}

fn list_zip(path: &Path) -> io::Result<Vec<Member>> {
    let file = fs::open_read(path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| io::Error::other(e.to_string()))?;
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let name = entry.name().map_err(zip_err)?.replace('\\', "/");
        let is_dir = entry.is_dir() || name.ends_with('/');
        out.push(Member {
            name: name.trim_end_matches('/').to_string(),
            is_dir,
            size: entry.size(),
        });
    }
    Ok(out)
}

fn list_tar(path: &Path, gz: bool) -> io::Result<Vec<Member>> {
    let file = fs::open_read(path)?;
    if gz {
        let dec = flate2::read::GzDecoder::new(file);
        read_tar_entries(dec)
    } else {
        read_tar_entries(file)
    }
}

fn read_tar_entries<R: Read>(reader: R) -> io::Result<Vec<Member>> {
    let mut archive = tar::Archive::new(reader);
    let mut out = Vec::new();
    for ent in archive.entries()? {
        let ent = ent?;
        let path = ent.path()?.to_string_lossy().replace('\\', "/");
        let is_dir = ent.header().entry_type().is_dir() || path.ends_with('/');
        out.push(Member {
            name: path.trim_end_matches('/').to_string(),
            is_dir,
            size: ent.size(),
        });
    }
    Ok(out)
}

pub fn extract_one(archive_path: &Path, inner: &str, dest: &Path) -> io::Result<u64> {
    if let Some(parent) = dest.parent() {
        fs::create_dir(parent)?;
    }
    match kind_of(archive_path) {
        Some(Kind::Zip) => extract_zip_one(archive_path, inner, dest),
        Some(Kind::Tar) => extract_tar_one(archive_path, inner, dest, false),
        Some(Kind::TarGz) => extract_tar_one(archive_path, inner, dest, true),
        None => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not an archive",
        )),
    }
}

fn extract_zip_one(archive_path: &Path, inner: &str, dest: &Path) -> io::Result<u64> {
    let file = fs::open_read(archive_path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| io::Error::other(e.to_string()))?;
    let want = inner.replace('\\', "/");
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let name = entry.name().map_err(zip_err)?.replace('\\', "/");
        if name.trim_end_matches('/') == want.trim_end_matches('/') && !entry.is_dir() {
            let mut out = fs::create_file(dest)?;
            let n = io::copy(&mut entry, &mut out)?;
            return Ok(n);
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, inner.to_string()))
}

fn extract_tar_one(archive_path: &Path, inner: &str, dest: &Path, gz: bool) -> io::Result<u64> {
    let file = fs::open_read(archive_path)?;
    let want = inner.replace('\\', "/");
    if gz {
        let dec = flate2::read::GzDecoder::new(file);
        copy_tar_member(dec, &want, dest)
    } else {
        copy_tar_member(file, &want, dest)
    }
}

fn copy_tar_member<R: Read>(reader: R, want: &str, dest: &Path) -> io::Result<u64> {
    let mut archive = tar::Archive::new(reader);
    for ent in archive.entries()? {
        let mut ent = ent?;
        let path = ent.path()?.to_string_lossy().replace('\\', "/");
        if path.trim_end_matches('/') == want.trim_end_matches('/') {
            let mut out = fs::create_file(dest)?;
            return io::copy(&mut ent, &mut out);
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, want.to_string()))
}

pub fn extract_tree(archive_path: &Path, prefix: &str, dest_dir: &Path) -> io::Result<u64> {
    fs::create_dir(dest_dir)?;
    let prefix = normalize_prefix(prefix);
    let mut bytes = 0u64;
    match kind_of(archive_path) {
        Some(Kind::Zip) => {
            let file = fs::open_read(archive_path)?;
            let mut archive =
                zip::ZipArchive::new(file).map_err(|e| io::Error::other(e.to_string()))?;
            for i in 0..archive.len() {
                let mut entry = archive
                    .by_index(i)
                    .map_err(|e| io::Error::other(e.to_string()))?;
                let name = entry.name().map_err(zip_err)?.replace('\\', "/");
                let Some(rel) = strip_prefix_path(&name, &prefix) else {
                    continue;
                };
                if rel.is_empty() || entry.is_dir() || name.ends_with('/') {
                    fs::create_dir(&dest_dir.join(rel.trim_end_matches('/')))?;
                    continue;
                }
                let target = dest_dir.join(rel);
                if let Some(parent) = target.parent() {
                    fs::create_dir(parent)?;
                }
                let mut out = fs::create_file(&target)?;
                bytes += io::copy(&mut entry, &mut out)?;
            }
        }
        Some(kind @ (Kind::Tar | Kind::TarGz)) => {
            let file = fs::open_read(archive_path)?;
            if kind == Kind::TarGz {
                bytes += extract_tar_prefix(flate2::read::GzDecoder::new(file), &prefix, dest_dir)?;
            } else {
                bytes += extract_tar_prefix(file, &prefix, dest_dir)?;
            }
        }
        None => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not an archive",
            ))
        }
    }
    Ok(bytes)
}

fn extract_tar_prefix<R: Read>(reader: R, prefix: &str, dest_dir: &Path) -> io::Result<u64> {
    let mut archive = tar::Archive::new(reader);
    let mut bytes = 0u64;
    for ent in archive.entries()? {
        let mut ent = ent?;
        let name = ent.path()?.to_string_lossy().replace('\\', "/");
        let Some(rel) = strip_prefix_path(&name, prefix) else {
            continue;
        };
        if rel.is_empty() || ent.header().entry_type().is_dir() {
            fs::create_dir(&dest_dir.join(rel.trim_end_matches('/')))?;
            continue;
        }
        let target = dest_dir.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir(parent)?;
        }
        let mut out = fs::create_file(&target)?;
        bytes += io::copy(&mut ent, &mut out)?;
    }
    Ok(bytes)
}

fn strip_prefix_path<'a>(name: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        Some(name.trim_start_matches('/'))
    } else {
        name.strip_prefix(prefix).or_else(|| {
            name.strip_prefix(prefix.trim_end_matches('/'))
                .map(|s| s.trim_start_matches('/'))
        })
    }
}

fn zip_opts() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
}

fn zip_err(err: impl ToString) -> io::Error {
    io::Error::other(err.to_string())
}

/// Add files to a new or rebuilt zip. Existing entries are kept.
pub fn zip_add(archive_path: &Path, files: &[(PathBuf, String)]) -> io::Result<()> {
    let tmp = archive_path.with_extension("zip.partial");
    {
        let out = fs::create_file(&tmp)?;
        let mut writer = zip::ZipWriter::new(out);
        if fs::exists(archive_path) && kind_of(archive_path) == Some(Kind::Zip) {
            let file = fs::open_read(archive_path)?;
            let mut existing = zip::ZipArchive::new(file).map_err(zip_err)?;
            for i in 0..existing.len() {
                let mut entry = existing.by_index(i).map_err(zip_err)?;
                let name = entry.name().map_err(zip_err)?.into_owned();
                if entry.is_dir() {
                    writer.add_directory(name, zip_opts()).map_err(zip_err)?;
                } else {
                    writer.start_file(name, zip_opts()).map_err(zip_err)?;
                    io::copy(&mut entry, &mut writer)?;
                }
            }
        }
        for (src, name) in files {
            if fs::is_dir(src) {
                writer
                    .add_directory(format!("{name}/"), zip_opts())
                    .map_err(zip_err)?;
                add_dir_to_zip(&mut writer, src, name)?;
            } else {
                writer.start_file(name, zip_opts()).map_err(zip_err)?;
                let mut input = fs::open_read(src)?;
                io::copy(&mut input, &mut writer)?;
            }
        }
        writer.finish().map_err(zip_err)?;
    }
    fs::rename(&tmp, archive_path).map(|_| ())
}

fn add_dir_to_zip<W: Write + io::Seek>(
    writer: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
) -> io::Result<()> {
    for info in fs::read_directory(dir)? {
        let inner = if prefix.is_empty() {
            info.name.clone()
        } else {
            format!("{prefix}/{}", info.name)
        };
        if info.is_dir {
            writer
                .add_directory(format!("{inner}/"), zip_opts())
                .map_err(zip_err)?;
            add_dir_to_zip(writer, &info.path, &inner)?;
        } else {
            writer.start_file(inner, zip_opts()).map_err(zip_err)?;
            let mut input = fs::open_read(&info.path)?;
            io::copy(&mut input, writer)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::env;

    #[test]
    fn zip_roundtrip_list() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-zip-{n}"));
        let _ = fs::remove_tree(&dir);
        fs::create_dir(&dir.join("sub")).unwrap();
        let file = dir.join("sub").join("a.txt");
        fs::write_bytes(&file, b"hello").unwrap();
        let zip_path = dir.join("t.zip");
        zip_add(&zip_path, &[(file, "sub/a.txt".to_string())]).unwrap();
        let root = list(&zip_path, "").unwrap();
        assert!(root.iter().any(|m| m.name == "sub" && m.is_dir));
        let inner = list(&zip_path, "sub").unwrap();
        assert!(inner.iter().any(|m| m.name == "a.txt" && m.size == 5));
        let _ = fs::remove_tree(&dir);
    }
}
