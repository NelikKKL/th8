//! Web entry point, the counterpart of main.cpp. For now it only opens a
//! th08.dat chosen by the user; nothing is sent anywhere.

use std::cell::RefCell;

use crate::pbg::PbgArchive::PbgArchive;
use crate::pbg::PbgFile::StoreFile;
use crate::Global::FileSystem;

#[derive(Default)]
struct WebState {
    input: Vec<u8>,
    output: Vec<u8>,
    archive: PbgArchive,
}

thread_local! {
    static STATE: RefCell<WebState> = RefCell::new(WebState::default());
}

fn with<R>(f: impl FnOnce(&mut WebState) -> R) -> R {
    STATE.with(|state| f(&mut state.borrow_mut()))
}

/// Buffer that JavaScript fills with the file before calling th08_load.
#[no_mangle]
pub extern "C" fn th08_input_alloc(size: usize) -> *mut u8 {
    with(|state| {
        state.input = vec![0; size];
        state.input.as_mut_ptr()
    })
}

/// Returns the number of entries, or -1 if this is not a valid archive.
#[no_mangle]
pub extern "C" fn th08_load() -> i32 {
    with(|state| {
        StoreFile("th08.dat", std::mem::take(&mut state.input));
        if state.archive.Load("th08.dat") {
            state.archive.GetEntries().len() as i32
        } else {
            -1
        }
    })
}

#[no_mangle]
pub extern "C" fn th08_entry_name(index: usize) -> usize {
    with(|state| {
        state.output = state.archive.GetEntries().get(index).map_or_else(Vec::new, |e| e.filename.clone().into_bytes());
        state.output.len()
    })
}

#[no_mangle]
pub extern "C" fn th08_entry_size(index: usize) -> u32 {
    with(|state| state.archive.GetEntries().get(index).map_or(0, |e| e.decompressedSize))
}

/// Decodes one entry and returns its length, or -1 on failure.
#[no_mangle]
pub extern "C" fn th08_extract(index: usize) -> i32 {
    with(|state| {
        let Some(name) = state.archive.GetEntries().get(index).map(|e| e.filename.clone()) else {
            return -1;
        };
        let data = state.archive.ReadDecompressEntry(&name).map(FileSystem::TryDecryptFromTable);
        match data {
            Some(data) => {
                state.output = data;
                state.output.len() as i32
            }
            None => -1,
        }
    })
}

#[no_mangle]
pub extern "C" fn th08_output_ptr() -> *const u8 {
    with(|state| state.output.as_ptr())
}
