mod common;

use common::store::MemoryStore;
use csmango_engine::{
    Archive, DemoPacking, DriverError, Failed, Problem, Reason, archive_of, packing_of,
    unpacked_demo,
};

#[test]
fn a_packing_is_told_by_the_first_bytes_and_anything_else_is_a_plain_demo() {
    let starts: [(&[u8], DemoPacking); 5] = [
        (&[0x28, 0xB5, 0x2F, 0xFD, 1], DemoPacking::Zstd),
        (&[0x1F, 0x8B, 8], DemoPacking::Gzip),
        (b"BZh91AY", DemoPacking::Bzip2),
        (b"PBDEMS2\0", DemoPacking::Plain),
        (b"", DemoPacking::Plain),
    ];
    for (start, packing) in starts {
        assert_eq!(packing_of(start), packing, "{start:?} reads as {packing:?}");
    }
}

#[test]
fn a_plain_demo_is_handed_back_and_a_packed_one_is_unpacked_by_the_library() {
    let library = MemoryStore::default();
    let plain = b"PBDEMS2\0 and the rest".to_vec();
    assert_eq!(
        unpacked_demo(plain.clone(), &library),
        Ok(plain.clone()),
        "a demo as the game writes it is not touched"
    );
    let mut gzipped = vec![0x1F, 0x8B];
    gzipped.extend_from_slice(&plain);
    assert_eq!(
        unpacked_demo(gzipped, &library),
        Ok(plain),
        "the test library unpacks by taking the first bytes off"
    );
}

#[test]
fn a_packed_demo_that_does_not_unpack_is_a_problem_with_the_reason_kept_aside() {
    let broken = DriverError {
        reason: Reason::PackedDemoBroken("unexpected end of stream".to_owned()),
    };
    let said = "unexpected end of stream".to_owned();
    assert_eq!(
        Failed::from(broken),
        Failed::said(Problem::PackedDemoBroken, said),
        "the user is told the demo does not unpack, and the tool's own text rides along"
    );
}

#[test]
fn an_archive_is_named_as_such_and_not_called_no_demo() {
    let library = MemoryStore::default();
    let archives: [(&[u8], Archive); 3] = [
        (b"PK\x03\x04 valve.dem", Archive::Zip),
        (b"Rar!\x1a\x07\x01\x00", Archive::Rar),
        (&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C, 0], Archive::SevenZip),
    ];
    for (file, archive) in archives {
        assert_eq!(
            unpacked_demo(file.to_vec(), &library),
            Err(Problem::DemoInArchive { archive }.into()),
            "{archive:?} is told to be unpacked first"
        );
    }
    assert_eq!(archive_of(b"PBDEMS2\0"), None, "a demo is no archive");
}
