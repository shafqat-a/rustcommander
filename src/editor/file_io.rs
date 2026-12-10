use super::Editor;
use crate::{encoding::Encoding, platform::fs};
use std::path::{Path, PathBuf};

pub(super) struct Contents {
    pub lines: Vec<String>,
    pub endings: Vec<String>,
    pub default_eol: String,
    pub encoding: Encoding,
    pub signature: bool,
    pub exists: bool,
}

pub(super) fn split_lines(text: &str) -> (Vec<String>, Vec<String>) {
    let mut lines = Vec::new();
    let mut endings = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(['\r', '\n']) {
        let suffix = &rest[i..];
        let size = if suffix.starts_with("\r\r\n") {
            3
        } else if suffix.starts_with("\r\n") {
            2
        } else {
            1
        };
        lines.push(rest[..i].to_owned());
        endings.push(suffix[..size].to_owned());
        rest = &suffix[size..];
    }
    lines.push(rest.to_owned());
    endings.push(String::new());
    (lines, endings)
}
impl Contents {
    pub fn read(
        path: &Path,
        preferred: Option<Encoding>,
        auto: bool,
        explicit: Option<Encoding>,
    ) -> Result<Self, String> {
        let exists = fs::exists(path);
        if exists && !fs::is_file(path) {
            return Err("Editor requires a regular file".into());
        }
        let bytes = if exists {
            fs::read_regular_bytes(path).map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };
        let fallback = preferred.unwrap_or_else(|| {
            if std::str::from_utf8(&bytes).is_ok() {
                Encoding::Utf8
            } else {
                Encoding::Latin1
            }
        });
        let (encoding, skip) = if let Some(enc) = explicit {
            let skip = if bytes.starts_with(enc.signature()) {
                enc.signature().len()
            } else {
                0
            };
            (enc, skip)
        } else if let Some(enc) = Encoding::signed(&bytes) {
            (enc, enc.signature().len())
        } else if auto {
            Encoding::detect(&bytes, fallback)
        } else {
            (fallback, 0)
        };
        let text = encoding.decode(&bytes[skip..])?;
        let (lines, endings) = split_lines(&text);
        let default_eol = endings
            .iter()
            .find(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| {
                if fs::prefer_crlf() {
                    "\r\n".into()
                } else {
                    "\n".into()
                }
            });
        Ok(Self {
            lines,
            endings,
            default_eol,
            encoding,
            signature: skip != 0,
            exists,
        })
    }
}

impl Editor {
    /// Reinterpret the original byte values of every edited line. Convert all lines
    /// first so an unrepresentable character leaves the current draft intact.
    pub(crate) fn reinterpret(&mut self, encoding: Encoding) -> Result<(), String> {
        let mut lines = Vec::with_capacity(self.lines.len());
        for (index, line) in self.lines.iter().enumerate() {
            let mut bytes = self.encoding.encode(line)?;
            if index == 0 && self.signature {
                bytes.splice(..0, self.encoding.signature().iter().copied());
            }
            lines.push(
                encoding
                    .decode(&bytes)
                    .map_err(|e| format!("Line {}: {e}", index + 1))?,
            );
        }
        self.signature = encoding == Encoding::Utf8 && lines[0].starts_with('\u{feff}');
        if self.signature {
            lines[0].remove(0);
        }
        self.lines = lines;
        self.col = self.col.min(self.lines[self.row].chars().count());
        self.encoding = encoding;
        self.editing = Default::default();
        if self.dirty {
            self.editing.unsaved_document();
        }
        Ok(())
    }

    pub(crate) fn reload_encoding(&mut self, encoding: Encoding) -> Result<(), String> {
        if !self.exists {
            self.encoding = encoding;
            self.signature = false;
            return Ok(());
        }
        let bytes = fs::read_regular_bytes(&self.path).map_err(|err| err.to_string())?;
        let signed = !encoding.signature().is_empty() && bytes.starts_with(encoding.signature());
        let skip = if signed {
            encoding.signature().len()
        } else {
            0
        };
        let (lines, eols) = split_lines(&encoding.decode(&bytes[skip..])?);
        self.default_eol = eols
            .iter()
            .find(|e| !e.is_empty())
            .cloned()
            .unwrap_or_else(|| self.default_eol.clone());
        self.crlf = self.default_eol == "\r\n";
        self.lines = lines;
        self.eols = eols;
        self.row = self.row.min(self.lines.len() - 1);
        self.top = self.top.min(self.row);
        self.col = self.col.min(self.lines[self.row].chars().count());
        self.encoding = encoding;
        self.signature = signed;
        self.disk_stamp = fs::editor_stamp(&self.path);
        self.editing = Default::default();
        self.dirty = false;
        Ok(())
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.save_as(self.path.clone())
    }
    pub fn save_as(&mut self, path: PathBuf) -> Result<(), String> {
        self.save_formatted(path, self.encoding, self.signature, None)
    }
    pub fn save_formatted(
        &mut self,
        path: PathBuf,
        encoding: Encoding,
        signature: bool,
        newline: Option<&str>,
    ) -> Result<(), String> {
        #[cfg(target_os="linux")]
        if let Some(doc)=&self.plugin_document {doc.validate_target(&path)?;}
        let mut text = String::new();
        for (i, line) in self.lines.iter().enumerate() {
            text.push_str(line);
            if i + 1 < self.lines.len() {
                let eol = self
                    .eols
                    .get(i)
                    .filter(|e| !e.is_empty())
                    .map_or(self.default_eol.as_str(), String::as_str);
                text.push_str(newline.unwrap_or(eol));
            }
        }
        // Complete conversion before touching either the destination or its backup.
        let encoded = encoding.encode(&text)?;
        let bytes = if signature && !encoding.signature().is_empty() {
            [encoding.signature(), &encoded].concat()
        } else {
            encoded
        };
        if fs::exists(&path) && !fs::is_file(&path) {
            return Err("Editor requires a regular file".into());
        }
        #[cfg(target_os = "linux")]
        for plugin in &self.native_plugins {
            plugin.editor_save(self.native_id, &self.path, &path, newline.unwrap_or(&self.default_eol), encoding.id());
        }
        if self.backup && fs::exists(&path) {
            let mut backup = path.as_os_str().to_owned();
            backup.push(".bak");
            fs::copy_file(
                &path,
                &PathBuf::from(backup),
                fs::CopyFlag::AllowOverwrite,
                None,
            )
            .map_err(|e| format!("Cannot create backup: {e}"))?;
        }
        fs::save_editor_bytes(&path, &bytes).map_err(|e| e.to_string())?;
        #[cfg(target_os="linux")]
        if let Some(doc)=&self.plugin_document {
            if path==doc.path {
                // A failed upload keeps the buffer dirty, and a retry must not
                // mistake our own temporary write for an outside edit.
                self.disk_stamp=fs::editor_stamp(&path);
                if let Err(error)=doc.upload() {self.dirty=true;return Err(error);}
            } else {
                self.plugin_document=None;
            }
        }
        if let Some(eol) = newline {
            self.default_eol = eol.into();
            self.crlf = eol == "\r\n";
            self.eols = self
                .lines
                .iter()
                .enumerate()
                .map(|(i, _)| {
                    if i + 1 < self.lines.len() {
                        eol.into()
                    } else {
                        String::new()
                    }
                })
                .collect();
        }
        if self.path != path {
            self.temporary_source = false;
        }
        self.path = path;
        self.encoding = encoding;
        self.signature = signature && !encoding.signature().is_empty();
        self.exists = true;
        self.disk_stamp = fs::editor_stamp(&self.path);
        self.mark_saved();
        self.dirty = false;
        Ok(())
    }
}
