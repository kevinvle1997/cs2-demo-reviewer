use crate::types::Bytes;

#[derive(Clone, Debug, PartialEq)]
pub struct MachineFacts {
    pub threads: u16,
    pub memory_total: Bytes,
    pub memory_free: Bytes,
    pub disk_free: Bytes,
}
