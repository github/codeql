use enum_dispatch::enum_dispatch;
use crate::block::{V0, V1, VersionedCompressedBlock};

pub struct Header { pub height: u32 }

#[enum_dispatch]
pub trait GetHeader {
    fn header(&self) -> &Header;
}
