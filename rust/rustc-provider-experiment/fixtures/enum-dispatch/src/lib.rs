pub mod block;
pub mod header;

pub use block::VersionedCompressedBlock;
pub use header::GetHeader;

pub fn height(b: &VersionedCompressedBlock) -> u32 {
    b.header().height
}
