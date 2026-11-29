//! Kani harnesses for the critical selection invariant.

use crate::tree::move_mask;

/// Moving the selection always lands on a selectable row, or on nothing when
/// the menu has no selectable rows.
#[kani::proof]
#[kani::unwind(6)]
fn move_mask_keeps_selection_valid() {
    let mask: [bool; 4] = [kani::any(), kani::any(), kani::any(), kani::any()];
    let current = if kani::any::<bool>() {
        let index: usize = kani::any();
        kani::assume(index < mask.len());
        Some(index)
    } else {
        None
    };
    let delta: isize = kani::any();
    kani::assume((-4..=4).contains(&delta));

    let result = move_mask(&mask, current, delta);
    match result {
        Some(index) => {
            assert!(index < mask.len());
            assert!(mask[index]);
        }
        None => assert!(!mask.iter().any(|selectable| *selectable)),
    }
}
