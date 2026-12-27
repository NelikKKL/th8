//! Portable parts of Global.cpp / Global.hpp.

use crate::Float3::Float3;
use crate::ZunMath::{ZUN_2PI, ZUN_PI};

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainCallbackResult {
    CHAIN_CALLBACK_RESULT_CONTINUE_AND_REMOVE_JOB = 0,
    CHAIN_CALLBACK_RESULT_CONTINUE = 1,
    CHAIN_CALLBACK_RESULT_EXECUTE_AGAIN = 2,
    CHAIN_CALLBACK_RESULT_BREAK = 3,
    CHAIN_CALLBACK_RESULT_EXIT_GAME_SUCCESS = 4,
    CHAIN_CALLBACK_RESULT_EXIT_GAME_ERROR = 5,
    CHAIN_CALLBACK_RESULT_RESTART_FROM_FIRST_JOB = 6,
}

/// The object that owns a chain and is handed to every callback.
pub trait ChainHost: Sized {
    fn chain(&mut self) -> &mut Chain<Self>;
}

pub type ChainCallback<H> = fn(&mut H, usize) -> ChainCallbackResult;
pub type ChainLifetimeCallback<H> = fn(&mut H, usize) -> i32;

pub struct ChainElem<H> {
    pub priority: i16,
    pub callback: Option<ChainCallback<H>>,
    pub addedCallback: Option<ChainLifetimeCallback<H>>,
    pub deletedCallback: Option<ChainLifetimeCallback<H>>,
    prev: Option<usize>,
    next: Option<usize>,
    pub arg: usize,
}

impl<H> ChainElem<H> {
    fn new(callback: Option<ChainCallback<H>>) -> Self {
        ChainElem {
            priority: 0,
            callback,
            addedCallback: None,
            deletedCallback: None,
            prev: None,
            next: None,
            arg: 0,
        }
    }
}

const CALC_HEAD: usize = 0;
const DRAW_HEAD: usize = 1;

/// Linked lists of ChainElem stored in an arena; a `usize` id replaces the pointer.
pub struct Chain<H> {
    elems: Vec<ChainElem<H>>,
}

impl<H: ChainHost> Chain<H> {
    pub fn new() -> Self {
        Chain { elems: vec![ChainElem::new(None), ChainElem::new(None)] }
    }

    pub fn CreateElem(&mut self, callback: ChainCallback<H>) -> usize {
        self.elems.push(ChainElem::new(Some(callback)));
        self.elems.len() - 1
    }

    pub fn GetElem(&mut self, id: usize) -> &mut ChainElem<H> {
        &mut self.elems[id]
    }

    pub fn AddToCalcChain(host: &mut H, elem: usize, priority: i16) -> i32 {
        Self::AddToChain(host, CALC_HEAD, elem, priority)
    }

    pub fn AddToDrawChain(host: &mut H, elem: usize, priority: i16) -> i32 {
        Self::AddToChain(host, DRAW_HEAD, elem, priority)
    }

    fn AddToChain(host: &mut H, head: usize, elem: usize, priority: i16) -> i32 {
        let mut res = 0;
        let arg = host.chain().elems[elem].arg;
        if let Some(added) = host.chain().elems[elem].addedCallback.take() {
            res = added(host, arg);
        }

        let elems = &mut host.chain().elems;
        elems[elem].priority = priority;

        let mut cur = head;
        while let Some(next) = elems[cur].next {
            if elems[cur].priority > priority {
                break;
            }
            cur = next;
        }

        if elems[cur].priority > priority {
            let prev = elems[cur].prev;
            elems[elem].next = Some(cur);
            elems[elem].prev = prev;
            if let Some(prev) = prev {
                elems[prev].next = Some(elem);
            }
            elems[cur].prev = Some(elem);
        } else {
            elems[elem].next = None;
            elems[elem].prev = Some(cur);
            elems[cur].next = Some(elem);
        }
        res
    }

    pub fn RunCalcChain(host: &mut H) -> i32 {
        Self::RunChain(host, CALC_HEAD, true)
    }

    pub fn RunDrawChain(host: &mut H) -> i32 {
        Self::RunChain(host, DRAW_HEAD, false)
    }

    /// Body shared by RunCalcChain and RunDrawChain; only calc can restart.
    fn RunChain(host: &mut H, head: usize, canRestart: bool) -> i32 {
        use ChainCallbackResult::*;

        'restart: loop {
            let mut updatedCount = 0;
            let mut current = Some(head);

            while let Some(id) = current {
                let callback = host.chain().elems[id].callback;
                if let Some(callback) = callback {
                    let arg = host.chain().elems[id].arg;
                    let mut result = callback(host, arg);
                    while result == CHAIN_CALLBACK_RESULT_EXECUTE_AGAIN {
                        result = callback(host, arg);
                    }

                    match result {
                        CHAIN_CALLBACK_RESULT_CONTINUE_AND_REMOVE_JOB => {
                            current = host.chain().elems[id].next;
                            Self::Cut(host, id);
                            updatedCount += 1;
                            continue;
                        }
                        CHAIN_CALLBACK_RESULT_EXIT_GAME_SUCCESS => return 0,
                        CHAIN_CALLBACK_RESULT_BREAK => return 1,
                        CHAIN_CALLBACK_RESULT_EXIT_GAME_ERROR => return -1,
                        CHAIN_CALLBACK_RESULT_RESTART_FROM_FIRST_JOB if canRestart => continue 'restart,
                        _ => {}
                    }
                    updatedCount += 1;
                }
                current = host.chain().elems[id].next;
            }
            return updatedCount;
        }
    }

    pub fn Cut(host: &mut H, to_remove: usize) {
        let elems = &mut host.chain().elems;
        // Head nodes and already removed elements have no `prev`.
        let Some(prev) = elems.get(to_remove).and_then(|elem| elem.prev) else {
            return;
        };
        let next = elems[to_remove].next;
        elems[to_remove].callback = None;
        elems[prev].next = next;
        if let Some(next) = next {
            elems[next].prev = Some(prev);
        }
        elems[to_remove].prev = None;
        elems[to_remove].next = None;

        let arg = elems[to_remove].arg;
        if let Some(deleted) = elems[to_remove].deletedCallback.take() {
            deleted(host, arg);
        }
    }

    /// ThreadClose belongs to Supervisor, which is not ported yet.
    pub fn Release(host: &mut H) {
        for head in [CALC_HEAD, DRAW_HEAD] {
            let mut ids = Vec::new();
            let mut current = host.chain().elems[head].next;
            while let Some(id) = current {
                ids.push(id);
                current = host.chain().elems[id].next;
            }
            for id in ids {
                Self::Cut(host, id);
            }
        }
    }
}

pub mod FileSystem {
    use crate::pbg::PbgArchive::PbgArchive;
    use crate::pbg::PbgFile::{LoadStoredFile, StoreFile};
    use crate::utils::DebugPrint;

    struct DecryptParams {
        key: u8,
        xorValue: u8,
        xorValueInc: u8,
        chunkSize: usize,
        maxBytesToDecrypt: i32,
    }

    const fn p(key: u8, xorValue: u8, xorValueInc: u8, chunkSize: usize, maxBytesToDecrypt: i32) -> DecryptParams {
        DecryptParams { key, xorValue, xorValueInc, chunkSize, maxBytesToDecrypt }
    }

    static g_DecryptParams: [DecryptParams; 8] = [
        p(0x5d, 0x1b, 0x37, 0x0040, 0x2800),
        p(0x74, 0x51, 0xe9, 0x0040, 0x3000),
        p(0x71, 0xc1, 0x51, 0x1400, 0x2000),
        p(0x8a, 0x03, 0x19, 0x1400, 0x7800),
        p(0x95, 0xab, 0xcd, 0x0200, 0x1000),
        p(0xb7, 0x12, 0x34, 0x0400, 0x2800),
        p(0x9d, 0x35, 0x97, 0x0080, 0x2800),
        p(0xaa, 0x99, 0x37, 0x0400, 0x1000),
    ];

    const g_CryptSignature: [u8; 3] = [0x85, 0xa4, 0xda];

    fn Unencrypted(size: usize, chunkSize: usize) -> usize {
        let rest = size % chunkSize;
        let tail = if rest < chunkSize / 4 { rest } else { 0 };
        tail + (size & 1)
    }

    /// Calls `visit(plain, cipher)` with the index pair of every transformed byte,
    /// in key stream order.
    fn Walk(size: usize, chunkSize: usize, maxBytes: i32, mut visit: impl FnMut(usize, usize)) {
        let mut chunk = chunkSize.max(1);
        let mut left = size.saturating_sub(Unencrypted(size, chunk));
        let mut budget = i64::from(maxBytes);
        let mut base = 0;
        let mut cipher = 0;

        while left > 0 && budget > 0 {
            chunk = chunk.min(left);
            for i in 0..(chunk + 1) / 2 {
                visit(base + chunk - 1 - 2 * i, cipher);
                cipher += 1;
            }
            for i in 0..chunk / 2 {
                visit(base + chunk - 2 - 2 * i, cipher);
                cipher += 1;
            }
            left -= chunk;
            base += chunk;
            budget -= chunk as i64;
        }
    }

    pub fn Decrypt(inData: &[u8], xorValue: u8, xorValueInc: u8, chunkSize: usize, maxBytes: i32) -> Vec<u8> {
        let mut out = inData.to_vec();
        let mut key = xorValue;
        Walk(inData.len(), chunkSize, maxBytes, |plain, cipher| {
            out[plain] = inData[cipher] ^ key;
            key = key.wrapping_add(xorValueInc);
        });
        out
    }

    pub fn Encrypt(inData: &[u8], xorValue: u8, xorValueInc: u8, chunkSize: usize, maxBytes: i32) -> Vec<u8> {
        let mut out = inData.to_vec();
        let mut key = xorValue;
        Walk(inData.len(), chunkSize, maxBytes, |plain, cipher| {
            out[cipher] = inData[plain] ^ key;
            key = key.wrapping_add(xorValueInc);
        });
        out
    }

    pub fn TryDecryptFromTable(inData: Vec<u8>) -> Vec<u8> {
        if inData.len() < 4 || (0..3).any(|i| i32::from(inData[i]) != i32::from(g_CryptSignature[i]) - 0x20 * (i as i32 + 1))
        {
            return inData;
        }
        let found = g_DecryptParams
            .iter()
            .enumerate()
            .find(|(i, params)| i32::from(inData[3]) == i32::from(params.key) - ((*i as i32) << 4) - 0x10);
        match found {
            // 4 bytes are skipped to exclude the encryption signature
            Some((_, params)) => Decrypt(
                &inData[4..],
                params.xorValue,
                params.xorValueInc,
                params.chunkSize,
                params.maxBytesToDecrypt,
            ),
            None => inData,
        }
    }

    pub fn OpenFile(archive: &mut PbgArchive, path: &str, isExternalResource: bool) -> Option<Vec<u8>> {
        if !isExternalResource {
            // Same quirk as the original: without a '/', the whole path is used,
            // even if it contains a backslash.
            let afterBackslash = path.rsplit('\\').next().unwrap_or(path);
            let entryname = match afterBackslash.rfind('/') {
                Some(index) => &afterBackslash[index + 1..],
                None => path,
            };
            if archive.GetEntryDecompressedSize(entryname) == 0 {
                DebugPrint(&format!("error : {entryname} is not found in arcfile."));
                return None;
            }
            DebugPrint(&format!("{entryname} Decode ... "));
            return archive.ReadDecompressEntry(entryname).map(TryDecryptFromTable);
        }

        DebugPrint(&format!("{path} Load ... "));
        LoadStoredFile(path).map(|data| TryDecryptFromTable(data.to_vec()))
    }

    pub fn CheckIfFileAlreadyExists(path: &str) -> bool {
        LoadStoredFile(path).is_some()
    }

    pub fn WriteDataToFile(path: &str, data: &[u8]) -> i32 {
        StoreFile(path, data.to_vec());
        0
    }
}

#[derive(Default)]
pub struct Rng {
    seed: u16,
    seedBackup: u16,
    generationCount: u32,
}

impl Rng {
    pub fn GetRandomU16(&mut self) -> u16 {
        let temp = (self.seed ^ 0x9630).wrapping_sub(0x6553);
        self.seed = ((temp & 0xc000) >> 14).wrapping_add(temp << 2);
        self.generationCount = self.generationCount.wrapping_add(1);
        self.seed
    }

    /// Assumes the left call runs first. The C++ source does not fix the order,
    /// so this still needs checking against th08.exe.
    pub fn GetRandomU32(&mut self) -> u32 {
        let high = u32::from(self.GetRandomU16());
        let low = u32::from(self.GetRandomU16());
        high << 16 | low
    }

    pub fn GetRandomF32(&mut self) -> f32 {
        self.GetRandomU32() as f32 / u32::MAX as f32
    }

    pub fn GetRandomF32Signed(&mut self) -> f32 {
        self.GetRandomU32() as f32 / i32::MAX as f32 - 1.0
    }

    pub fn ResetGenerationCount(&mut self) {
        self.generationCount = 0;
    }
    pub fn SaveSeed(&mut self) {
        self.seedBackup = self.seed;
    }
    pub fn RestoreSeed(&mut self) {
        self.seed = self.seedBackup;
    }
    pub fn SetSeed(&mut self, newSeed: u16) {
        self.seed = newSeed;
    }
    pub fn GetSeed(&self) -> u16 {
        self.seed
    }
    pub fn GetRandomU16InRange(&mut self, range: u16) -> u16 {
        if range != 0 { self.GetRandomU16() % range } else { 0 }
    }
    pub fn GetRandomU32InRange(&mut self, range: u32) -> u32 {
        if range != 0 { self.GetRandomU32() % range } else { 0 }
    }
    pub fn GetRandomF32InRange(&mut self, range: f32) -> f32 {
        self.GetRandomF32() * range
    }
    pub fn GetRandomF32SignedInRange(&mut self, range: f32) -> f32 {
        self.GetRandomF32Signed() * range
    }
}

pub fn AddNormalizeAngle(mut a: f32, b: f32) -> f32 {
    let mut i = 0;
    a += b;
    while a > ZUN_PI {
        a -= ZUN_2PI;
        i += 1;
        if i > 17 {
            break;
        }
    }
    while a < -ZUN_PI {
        a += ZUN_2PI;
        i += 1;
        if i > 17 {
            break;
        }
    }
    a
}

pub fn Rotate(outVector: &mut Float3, point: &Float3, angle: f32) {
    let (sinOut, cosOut) = angle.sin_cos();
    outVector.x = cosOut * point.x - sinOut * point.y;
    outVector.y = cosOut * point.y + sinOut * point.x;
}
