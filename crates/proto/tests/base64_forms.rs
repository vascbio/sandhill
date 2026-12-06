//! Every form of base64 a kernel sends decodes to the same bytes
//! (`docs/design/property-tests-plan.md`, section 2.1, 13f43cfc): Ark
//! leaves the padding off, IRkernel breaks the text into lines of 72, and
//! a reader that wanted one exact form showed most R plots as a broken
//! picture.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use proptest::prelude::*;
use sandhill_proto::decode_base64;

/// Line breaks and spaces a kernel or a JSON writer can put in the text.
fn breaks() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec!["\n", "\r\n", " ", "\t", "\n\n"])
}

proptest! {
    #[test]
    fn every_form_a_kernel_sends_decodes_to_the_same_bytes(
        bytes in prop::collection::vec(any::<u8>(), 0..300),
        padded in any::<bool>(),
        width in 1..100usize,
        cuts in prop::collection::vec((any::<prop::sample::Index>(), breaks()), 0..6),
        trailing in prop::option::of(breaks()),
    ) {
        let mut text = STANDARD.encode(&bytes);
        if !padded {
            text.truncate(text.trim_end_matches('=').len());
        }
        // Broken into lines of `width`, as IRkernel does with 72.
        let lines: Vec<String> = text
            .as_bytes()
            .chunks(width)
            .map(|line| String::from_utf8(line.to_vec()).unwrap())
            .collect();
        let mut joined = lines.join("\n");
        // And broken anywhere else too.
        for (at, gap) in cuts {
            let at = at.index(joined.len() + 1);
            joined.insert_str(at, gap);
        }
        if let Some(gap) = trailing {
            joined.push_str(gap);
        }
        prop_assert_eq!(decode_base64(&joined).unwrap(), bytes);
    }
}

#[test]
fn ark_without_padding_and_irkernel_in_lines_decode_alike() {
    // "GAPDH" as Ark sends it (no padding) and as IRkernel does (lines).
    assert_eq!(decode_base64("R0FQREg").unwrap(), b"GAPDH");
    assert_eq!(decode_base64("R0FQ\nREg=\n").unwrap(), b"GAPDH");
}
