//! Checks the Rust port against values produced by the original C++ (g++ build)
//! on synthetic data. No game files are needed.
#![allow(non_snake_case, non_upper_case_globals)]

mod vectors;

use th08::pbg::Lzss::Lzss;
use th08::pbg::PbgArchive::PbgArchive;
use th08::pbg::PbgFile::StoreFile;
use th08::Global::{Chain, ChainCallbackResult, ChainHost, FileSystem, Rng};

fn generate(size: usize, mode: u32) -> Vec<u8> {
    let mut state = 0x12345678u32.wrapping_add(size as u32);
    (0..size)
        .map(|i| {
            state = state.wrapping_mul(1103515245).wrapping_add(12345);
            let r = state >> 16;
            match mode {
                0 => r as u8,
                1 => (r % 4) as u8,
                _ => ((i / 7) % 13) as u8,
            }
        })
        .collect()
}

fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf29ce484222325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

#[test]
fn lzss_matches_cpp() {
    for &(mode, size, encodedSize, hash) in vectors::LZSS {
        let input = generate(size, mode);
        let encoded = Lzss::Encode(&input);
        assert_eq!((encoded.len(), fnv(&encoded)), (encodedSize, hash), "mode {mode} size {size}");
        assert_eq!(Lzss::Decode(&encoded, size), Some(input), "mode {mode} size {size}");
    }
}

#[test]
fn crypt_matches_cpp() {
    for &(size, xorValue, inc, chunk, max, encrypted, decrypted) in vectors::CRYPT {
        let input = generate(size, 0);
        let e = FileSystem::Encrypt(&input, xorValue, inc, chunk as usize, max);
        assert_eq!(fnv(&e), encrypted, "Encrypt size {size}");
        assert_eq!(fnv(&FileSystem::Decrypt(&input, xorValue, inc, chunk as usize, max)), decrypted, "Decrypt size {size}");
        assert_eq!(FileSystem::Decrypt(&e, xorValue, inc, chunk as usize, max), input);
    }
}

#[test]
fn rng_matches_cpp() {
    let mut rng = Rng::default();
    rng.SetSeed(0x1234);
    for expected in vectors::RNG_U16 {
        assert_eq!(rng.GetRandomU16(), expected);
    }
}

#[test]
fn reads_synthetic_archive() {
    let payload = generate(5000, 2);
    let compressed = Lzss::Encode(&payload);
    let dataOffset = 16u32;
    let tableOffset = dataOffset + compressed.len() as u32;

    let mut table = b"test.bin\0".to_vec();
    for value in [dataOffset, payload.len() as u32, 0] {
        table.extend_from_slice(&value.to_le_bytes());
    }
    let mut header = Vec::new();
    for value in [1 + 123456, tableOffset + 345678, table.len() as u32 + 567891] {
        header.extend_from_slice(&value.to_le_bytes());
    }

    let mut file = b"PBGZ".to_vec();
    file.extend(FileSystem::Encrypt(&header, 0x1b, 0x37, 12, 0x400));
    file.extend(compressed);
    file.extend(FileSystem::Encrypt(&Lzss::Encode(&table), 0x3e, 0x9b, 0x80, 0x400));
    StoreFile("test.dat", file);

    let mut archive = PbgArchive::new();
    assert!(archive.Load("test.dat"));
    assert_eq!(archive.GetEntryDecompressedSize("TEST.BIN"), 5000);
    assert_eq!(archive.ReadDecompressEntry("test.bin"), Some(payload));
    assert_eq!(archive.ReadDecompressEntry("missing"), None);
}

struct Host {
    chain: Chain<Host>,
    log: Vec<usize>,
}

impl ChainHost for Host {
    fn chain(&mut self) -> &mut Chain<Host> {
        &mut self.chain
    }
}

fn record(host: &mut Host, arg: usize) -> ChainCallbackResult {
    host.log.push(arg);
    if arg == 2 {
        ChainCallbackResult::CHAIN_CALLBACK_RESULT_CONTINUE_AND_REMOVE_JOB
    } else {
        ChainCallbackResult::CHAIN_CALLBACK_RESULT_CONTINUE
    }
}

#[test]
fn chain_runs_by_priority() {
    let mut host = Host { chain: Chain::new(), log: Vec::new() };
    for (arg, priority) in [(3, 9), (1, 1), (2, 4), (4, 9)] {
        let elem = host.chain.CreateElem(record);
        host.chain.GetElem(elem).arg = arg;
        Chain::AddToCalcChain(&mut host, elem, priority);
    }
    assert_eq!(Chain::RunCalcChain(&mut host), 4);
    assert_eq!(Chain::RunCalcChain(&mut host), 3);
    assert_eq!(host.log, [1, 2, 3, 4, 1, 3, 4]);
}
