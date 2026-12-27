//! CPbgFile over an in-memory file system: the browser has no Win32 file API.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub const FILE_BEGIN: u32 = 0;
pub const FILE_CURRENT: u32 = 1;
pub const FILE_END: u32 = 2;

pub const g_PbgFileSeekModes: [u32; 3] = [FILE_BEGIN, FILE_CURRENT, FILE_END];
pub const g_PbgFileOpenModes: [&str; 3] = ["r", "w", "a"];

thread_local! {
    static FILES: RefCell<HashMap<String, Rc<Vec<u8>>>> = RefCell::new(HashMap::new());
}

/// Put a user-supplied or game-written file into the in-memory file system.
pub fn StoreFile(path: &str, data: Vec<u8>) {
    FILES.with(|files| files.borrow_mut().insert(path.to_string(), Rc::new(data)));
}

pub fn LoadStoredFile(path: &str) -> Option<Rc<Vec<u8>>> {
    FILES.with(|files| files.borrow().get(path).cloned())
}

pub trait IPbgFile {
    fn Open(&mut self, filename: &str, mode: &str) -> bool;
    fn Close(&mut self);
    fn Read(&mut self, data: &mut [u8]) -> usize;
    fn Write(&mut self, data: &[u8]) -> bool;
    fn Tell(&self) -> usize;
    fn GetSize(&self) -> usize;
    fn Seek(&mut self, offset: usize, seekFrom: u32) -> bool;
}

#[derive(Default)]
enum Handle {
    #[default]
    Closed,
    Reading(Rc<Vec<u8>>),
    Writing(String, Vec<u8>),
}

#[derive(Default)]
pub struct CPbgFile {
    m_hFile: Handle,
    m_Position: usize,
}

impl CPbgFile {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ReadWholeFile(&mut self, maxSize: usize) -> Option<Vec<u8>> {
        match &self.m_hFile {
            Handle::Reading(data) if data.len() <= maxSize => Some(data.to_vec()),
            _ => None,
        }
    }

    pub fn ReadInt(&mut self) -> Option<i32> {
        let mut bytes = [0u8; 4];
        (self.Read(&mut bytes) == 4).then(|| i32::from_le_bytes(bytes))
    }
}

impl IPbgFile for CPbgFile {
    fn Open(&mut self, filename: &str, mode: &str) -> bool {
        self.Close();
        match mode.chars().find(|c| matches!(c, 'r' | 'w' | 'a')) {
            Some('r') => match LoadStoredFile(filename) {
                Some(data) => {
                    self.m_hFile = Handle::Reading(data);
                    true
                }
                None => false,
            },
            Some(kind) => {
                let data = match LoadStoredFile(filename) {
                    Some(old) if kind == 'a' => old.to_vec(),
                    _ => Vec::new(),
                };
                self.m_Position = data.len();
                self.m_hFile = Handle::Writing(filename.to_string(), data);
                true
            }
            None => false,
        }
    }

    fn Close(&mut self) {
        if let Handle::Writing(path, data) = std::mem::take(&mut self.m_hFile) {
            StoreFile(&path, data);
        }
        self.m_Position = 0;
    }

    fn Read(&mut self, data: &mut [u8]) -> usize {
        let Handle::Reading(file) = &self.m_hFile else {
            return 0;
        };
        let start = self.m_Position.min(file.len());
        let count = data.len().min(file.len() - start);
        data[..count].copy_from_slice(&file[start..start + count]);
        self.m_Position = start + count;
        count
    }

    fn Write(&mut self, data: &[u8]) -> bool {
        let Handle::Writing(_, file) = &mut self.m_hFile else {
            return false;
        };
        let end = self.m_Position + data.len();
        if file.len() < end {
            file.resize(end, 0);
        }
        file[self.m_Position..end].copy_from_slice(data);
        self.m_Position = end;
        true
    }

    fn Tell(&self) -> usize {
        self.m_Position
    }

    fn GetSize(&self) -> usize {
        match &self.m_hFile {
            Handle::Closed => 0,
            Handle::Reading(data) => data.len(),
            Handle::Writing(_, data) => data.len(),
        }
    }

    /// Only forward offsets, as with the unsigned DWORD the game passes.
    fn Seek(&mut self, offset: usize, seekFrom: u32) -> bool {
        if matches!(self.m_hFile, Handle::Closed) {
            return false;
        }
        let base = match seekFrom {
            FILE_CURRENT => self.m_Position,
            FILE_END => self.GetSize(),
            _ => 0,
        };
        self.m_Position = base.saturating_add(offset);
        true
    }
}

impl Drop for CPbgFile {
    fn drop(&mut self) {
        self.Close();
    }
}
