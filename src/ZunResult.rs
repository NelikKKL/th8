#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZunResult {
    ZUN_SUCCESS = 0,
    ZUN_ERROR = -1,
}
