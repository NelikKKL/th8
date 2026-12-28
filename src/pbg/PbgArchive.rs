use crate::pbg::Lzss::Lzss;
use crate::pbg::PbgFile::{g_PbgFileOpenModes, g_PbgFileSeekModes, CPbgFile, IPbgFile};
use crate::utils::DebugPrint;
use crate::Global::FileSystem;

/// Guards against absurd sizes in a damaged archive.
const MAX_ENTRY_SIZE: usize = 256 * 1024 * 1024;

pub struct PbgArchiveEntry {
    pub filename: String,
    pub dataOffset: u32,
    pub decompressedSize: u32,
    pub unconsumedMetadata: u32,
}

#[derive(Default)]
pub struct PbgArchive {
    m_Entries: Vec<PbgArchiveEntry>,
    m_NumOfEntries: usize,
    m_Filename: Option<String>,
    m_FileAbstraction: Option<CPbgFile>,
}

impl PbgArchive {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn Load(&mut self, filename: &str) -> bool {
        self.Release();
        DebugPrint(&format!("info : {filename} open arcfile"));
        self.m_FileAbstraction = Some(CPbgFile::new());

        if self.ParseHeader(filename).is_some() {
            self.m_Filename = Some(self.CopyFileName(filename.as_bytes()));
            return true;
        }

        DebugPrint(&format!("info : {filename} not found"));
        self.Release();
        false
    }

    pub fn Release(&mut self) {
        if let Some(filename) = self.m_Filename.take() {
            DebugPrint(&format!("info : {filename} close arcfile"));
        }
        self.m_Entries.clear();
        self.m_FileAbstraction = None;
        self.m_NumOfEntries = 0;
    }

    pub fn ReadDecompressEntry(&mut self, filename: &str) -> Option<Vec<u8>> {
        let index = self.FindEntryIndex(filename)?;
        let dataOffset = self.m_Entries[index].dataOffset;
        let decompressedSize = self.m_Entries[index].decompressedSize as usize;
        // m_Entries ends with a sentinel, so index + 1 is always valid.
        let compressedSize = self.m_Entries[index + 1].dataOffset.checked_sub(dataOffset)? as usize;
        if compressedSize > MAX_ENTRY_SIZE || decompressedSize > MAX_ENTRY_SIZE {
            return None;
        }

        let archive = self.m_Filename.as_deref()?;
        let file = self.m_FileAbstraction.as_mut()?;
        if !file.Open(archive, g_PbgFileOpenModes[0]) {
            return None;
        }
        let mut compressedData = vec![0u8; compressedSize];
        if !file.Seek(dataOffset as usize, g_PbgFileSeekModes[0]) || file.Read(&mut compressedData) == 0 {
            DebugPrint(&format!("info : {archive} error"));
            return None;
        }

        Lzss::Decode(&compressedData, decompressedSize)
    }

    pub fn GetEntryDecompressedSize(&self, filename: &str) -> u32 {
        self.FindEntry(filename).map_or(0, |entry| entry.decompressedSize)
    }

    pub fn GetEntries(&self) -> &[PbgArchiveEntry] {
        &self.m_Entries[..self.m_NumOfEntries]
    }

    fn FindEntryIndex(&self, filename: &str) -> Option<usize> {
        self.GetEntries().iter().position(|entry| entry.filename.eq_ignore_ascii_case(filename))
    }

    pub fn FindEntry(&self, filename: &str) -> Option<&PbgArchiveEntry> {
        self.FindEntryIndex(filename).map(|index| &self.m_Entries[index])
    }

    fn ParseHeader(&mut self, filename: &str) -> Option<()> {
        let file = self.m_FileAbstraction.as_mut()?;
        if !file.Open(filename, g_PbgFileOpenModes[0]) {
            return None;
        }
        // 'ZGBP' in MSVC, the bytes "PBGZ" in the file.
        if file.ReadInt()? != i32::from_le_bytes(*b"PBGZ") {
            return None;
        }

        let mut header = [0u8; 12];
        if file.Read(&mut header) != header.len() {
            return None;
        }
        let header = FileSystem::Decrypt(&header, 0x1b, 0x37, 12, 0x400);
        let mut cursor = &header[..];
        let numOfEntries = (Self::SeekPastInt(&mut cursor)? as i32).wrapping_sub(123456);
        let fileTableOffset = Self::SeekPastInt(&mut cursor)?.wrapping_sub(345678);
        let decompressedSize = Self::SeekPastInt(&mut cursor)?.wrapping_sub(567891) as usize;

        if numOfEntries <= 0 || decompressedSize > MAX_ENTRY_SIZE {
            return None;
        }
        let size = file.GetSize().checked_sub(fileTableOffset as usize).filter(|&size| size > 0)?;
        file.Seek(fileTableOffset as usize, g_PbgFileSeekModes[0]);

        let mut fileTableBuffer = vec![0u8; size];
        if file.Read(&mut fileTableBuffer) != size {
            return None;
        }
        let fileTableBuffer = FileSystem::Decrypt(&fileTableBuffer, 0x3e, 0x9b, 0x80, 0x400);
        let entryBuffer = Lzss::Decode(&fileTableBuffer, decompressedSize)?;

        self.m_Entries = self.AllocEntries(&entryBuffer, numOfEntries as usize, fileTableOffset)?;
        self.m_NumOfEntries = numOfEntries as usize;
        Some(())
    }

    fn AllocEntries(&self, entryBuffer: &[u8], count: usize, dataOffset: u32) -> Option<Vec<PbgArchiveEntry>> {
        let mut entryData = entryBuffer;
        let mut buffer = Vec::new();
        for _ in 0..count {
            let filename = self.CopyFileName(Self::SeekPastString(&mut entryData)?);
            buffer.push(PbgArchiveEntry {
                filename,
                dataOffset: Self::SeekPastInt(&mut entryData)?,
                decompressedSize: Self::SeekPastInt(&mut entryData)?,
                unconsumedMetadata: Self::SeekPastInt(&mut entryData)?,
            });
        }
        buffer.push(PbgArchiveEntry { filename: String::new(), dataOffset, decompressedSize: 0, unconsumedMetadata: 0 });
        Some(buffer)
    }

    fn CopyFileName(&self, filename: &[u8]) -> String {
        String::from_utf8_lossy(filename).into_owned()
    }

    /// Unlike the C++ version, returns the value that was skipped over.
    fn SeekPastInt(ptr: &mut &[u8]) -> Option<u32> {
        let bytes = ptr.get(..4)?;
        let value = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        *ptr = &ptr[4..];
        Some(value)
    }

    /// Unlike the C++ version, returns the string that was skipped over.
    fn SeekPastString<'a>(ptr: &mut &'a [u8]) -> Option<&'a [u8]> {
        let data: &'a [u8] = *ptr;
        let length = data.iter().position(|&byte| byte == 0)?;
        *ptr = &data[length + 1..];
        Some(&data[..length])
    }
}
