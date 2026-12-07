use crate::header::{GetHeader, Header};
use enum_dispatch::enum_dispatch;

pub struct V0 { pub h: Header }
pub struct V1 { pub h: Header, pub extra: u8 }

impl GetHeader for V0 { fn header(&self) -> &Header { &self.h } }
impl GetHeader for V1 { fn header(&self) -> &Header { &self.h } }

#[enum_dispatch(GetHeader)]
pub enum VersionedCompressedBlock {
    V0(V0),
    V1(V1),
}
