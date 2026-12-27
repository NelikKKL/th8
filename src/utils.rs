/// Variadic in C++; callers use `format!` here. Silent in release builds.
pub fn DebugPrint(message: &str) {
    if cfg!(debug_assertions) {
        eprintln!("DEBUG: {message}");
    }
}

pub fn GuiDebugPrint(message: &str) {
    DebugPrint(message);
}
